use super::support;
use babylon_kernel::replay::ReplaySessionId;
use babylon_practice_contract::OrganizerReportSharing;
use babylon_practice_contract::ResolvedOrganizerPeriod;
use babylon_practice_contract::{
    OrganizerAidBinding, OrganizerAidCashStatus, OrganizerAidKind, OrganizerAidMaterialPostings,
    OrganizerAidSupport, OrganizerAidSupportStatus, OrganizerChoice, OrganizerCollectionFact,
    OrganizerCollectionMandate, OrganizerCollectionOutcome, OrganizerCommitment, OrganizerConfig,
    OrganizerContribution, OrganizerError, OrganizerGiftConsent, OrganizerHouseholdBinding,
    OrganizerOutcome, OrganizerParticipant, OrganizerPartner, OrganizerPartnerPolicy,
    OrganizerPartnerResponse, OrganizerPeriodJournal, OrganizerPeriodJournalEntries,
    OrganizerPeriodTimeResources, OrganizerRefusal, OrganizerState, OrganizerTimeBinding,
    OrganizerTimeBindingMode, OrganizerTimeUse, OrganizerWorkplaceFacts, PracticeId,
    PracticeResourceAllocationMode, PracticeResourceCapacity, PracticeResourceId,
    PracticeResourceOwner, PracticeTargetTag, ORGANIZER_SCHEMA_VERSION,
};
use babylon_practice_contract::{OrganizerCommand, OrganizerObservation};
use std::collections::BTreeSet;

pub(super) fn captured() -> OrganizerConfig {
    let mut config = support::config();
    for (contributor_id, actor_id) in [(204, 105), (205, 106)] {
        config.participants.push(OrganizerParticipant {
            contributor_id,
            label: format!("Independent body {contributor_id}"),
            available_hours: 8,
            commitments: vec![OrganizerContribution { actor_id, hours: 8 }],
            concern: String::new(),
            objection: String::new(),
            review_condition: String::new(),
        });
    }
    config.time_binding = OrganizerTimeBindingMode::Household {
        bindings: config
            .participants
            .iter()
            .map(|row| OrganizerHouseholdBinding {
                contributor_id: row.contributor_id,
                principal_id: [u8::try_from(row.contributor_id)
                    .expect("the fixture value fits the target range");
                    32],
            })
            .collect(),
    };
    config.aid_bindings = [
        (OrganizerAidKind::Local, 105, 204, 51),
        (OrganizerAidKind::Remote, 106, 205, 52),
    ]
    .into_iter()
    .map(|(kind, actor, contributor, tag)| OrganizerAidBinding {
        report_sharing: OrganizerReportSharing::withheld(),
        kind,
        mandate_id: [tag; 32],
        source_hash: [tag + 10; 32],
        donor_contributor_id: 201,
        recipient_contributor_id: contributor,
        donor_principal_id: [201; 32],
        recipient_principal_id: [u8::try_from(contributor)
            .expect("the fixture value fits the target range"); 32],
        social_class_target: [tag + 20; 32],
        receiving_consent: OrganizerGiftConsent::Accept,
        cash_receiving_consent: OrganizerGiftConsent::Accept,
        maximum_food_quantity: 4,
        maximum_cash_micros: 1_450_000_000,
        initial_food_quantity: 1,
        initial_cash_micros: 0,
        partner: OrganizerPartner {
            actor_id: actor,
            authority_id: [tag; 16],
            label: format!("Aid body {actor}"),
            policy: OrganizerPartnerPolicy::Participate,
            permits_work_report: false,
            permits_maintenance_report: false,
        },
        coordination_hours: 3,
    })
    .collect();
    babylon_practice_contract::validate_organizer_config(&config)
        .expect("the authored organizer config passes validation");
    config
}
pub(crate) fn time(
    config: &OrganizerConfig,
    recipient: u64,
    available: u64,
) -> OrganizerPeriodTimeResources {
    let unit = babylon_practice_contract::organizer_time_unit_id();
    OrganizerPeriodTimeResources {
        period: 1,
        unit_id: unit,
        bindings: config
            .participants
            .iter()
            .map(|row| OrganizerTimeBinding {
                contributor_id: row.contributor_id,
                budget_id: PracticeResourceId::from_bytes(
                    [u8::try_from(row.contributor_id)
                        .expect("the fixture value fits the target range"); 32],
                ),
            })
            .collect(),
        capacities: config
            .participants
            .iter()
            .map(|row| PracticeResourceCapacity {
                owner: PracticeResourceOwner::Shared,
                resource_id: PracticeResourceId::from_bytes(
                    [u8::try_from(row.contributor_id)
                        .expect("the fixture value fits the target range"); 32],
                ),
                unit_id: unit,
                mode: PracticeResourceAllocationMode::DivisibleProRata,
                available: if row.contributor_id == recipient {
                    available
                } else {
                    row.available_hours
                },
            })
            .collect(),
    }
}

#[test]
fn gift_admission_precedes_recipient_time_and_practice_can_fail_afterward() {
    let config = captured();
    let opening = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the authored config admits an opening organizer state");
    let accepted = babylon_practice_contract::admit_organizer(
        &config,
        &opening,
        &support::command(&config, &opening, OrganizerChoice::LocalAid),
    )
    .expect("the fixture admits the organizer actor");
    let gift = babylon_practice_contract::organizer_aid_commitment(&config, &opening, &accepted)
        .expect("the authored aid commitment builds");
    assert_eq!(gift.commitment.resolves_period, 1);
    assert_eq!(gift.recipient_actor_id, 105);
    let next = resolve_supported_aid(
        &config,
        &opening,
        &support::facts(1, 160),
        Some(&accepted),
        &time(&config, 204, 0),
    )
    .expect("the supported aid resolves");
    let receipt = &next
        .journal
        .aid_receipts
        .last()
        .expect("the fixture sequence is non-empty")
        .practice;
    assert_eq!(receipt.outcome, OrganizerOutcome::InsufficientTime);
    assert_eq!(receipt.time_use.len(), 0);
    assert_eq!(next.standing, opening.standing);
    assert_eq!(next.contact_products.len(), 0);
    assert_eq!(
        next.agreements,
        babylon_practice_contract::reduce_organizer_products(
            &config,
            &opening,
            &support::facts(1, 160)
        )
        .expect("the organizer products aggregate")
        .agreements
    );
    babylon_practice_contract::validate_organizer_aid_commitment(&config, &gift)
        .expect("the authored fixture satisfies the rule");
}

#[test]
fn captured_receiving_consent_does_not_force_partner_practice() {
    let mut config = captured();
    config.aid_bindings[0].partner.policy = OrganizerPartnerPolicy::Refuse;
    let opening = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the authored config admits an opening organizer state");
    let accepted = babylon_practice_contract::admit_organizer(
        &config,
        &opening,
        &support::command(&config, &opening, OrganizerChoice::LocalAid),
    )
    .expect("the fixture admits the organizer actor");
    let gift = babylon_practice_contract::organizer_aid_commitment(&config, &opening, &accepted)
        .expect("the authored aid commitment builds");
    let next = resolve_supported_aid(
        &config,
        &opening,
        &support::facts(1, 160),
        Some(&accepted),
        &time(&config, 204, 0),
    )
    .expect("the supported aid resolves");
    let receipt = &next
        .journal
        .aid_receipts
        .last()
        .expect("the fixture sequence is non-empty")
        .practice;
    assert_eq!(receipt.partner_response, OrganizerPartnerResponse::Refused);
    assert_eq!(receipt.outcome, OrganizerOutcome::AidPracticeUncompleted);
    assert_eq!(receipt.hours_spent, 3);
    assert!(receipt
        .time_use
        .iter()
        .all(|row| row.actor_id == config.controlled_actor_id));
    assert_eq!(next.contact_products.len(), 0);
    babylon_practice_contract::validate_organizer_aid_commitment(&config, &gift)
        .expect("the authored fixture satisfies the rule");
}

#[test]
fn both_actual_practices_use_mutual_aid_and_separate_authorities() {
    let config = captured();
    let opening = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the authored config admits an opening organizer state");
    let accepted = babylon_practice_contract::admit_organizer(
        &config,
        &opening,
        &support::command(&config, &opening, OrganizerChoice::LocalAid),
    )
    .expect("the fixture admits the organizer actor");
    let batch = babylon_practice_contract::organizer_resolved_action_batch(
        &config,
        &opening,
        Some(&accepted),
    )
    .expect("the authored resolved batch builds");
    assert_eq!(batch.items.len(), 2);
    let mut authorities = BTreeSet::new();
    for row in &batch.items {
        assert_eq!(row.intent.practice_id, PracticeId::MutualAid);
        assert_eq!(row.intent.target.tag, PracticeTargetTag::SocialClass);
        assert_eq!(
            row.intent.target.identity.as_bytes(),
            config.aid_bindings[0].social_class_target
        );
        assert_eq!(
            row.intent.parameters.len(),
            2,
            "both selected legs are authenticated semantic parameters"
        );
        assert_eq!(row.intent.evidence_digests, vec![[51; 32], [61; 32]]);
        authorities.insert(row.intent.input_authority_id);
    }
    assert_eq!(authorities.len(), 2);
    let next = resolve_supported_aid(
        &config,
        &opening,
        &support::facts(1, 160),
        Some(&accepted),
        &time(&config, 204, 8),
    )
    .expect("the supported aid resolves");
    let receipt = &next
        .journal
        .aid_receipts
        .last()
        .expect("the fixture sequence is non-empty")
        .practice;
    assert_eq!(receipt.outcome, OrganizerOutcome::AidPracticeCompleted);
    assert_eq!(receipt.time_use.iter().map(|row| row.hours).sum::<u64>(), 5);
    assert_eq!(next.contact_products.len(), 0);
}

#[test]
fn pending_gift_is_exact_retry_and_refuses_conflicting_nonce_stale_or_source() {
    let config = captured();
    let opening = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the authored config admits an opening organizer state");
    let command = support::command(&config, &opening, OrganizerChoice::LocalAid);
    let first =
        babylon_practice_contract::admit_organizer_aid_pending(&config, &opening, &command, None)
            .expect(
                "the fixture call `admit_organizer_aid_pending` succeeds for the authored inputs",
            );
    assert_eq!(
        babylon_practice_contract::admit_organizer_aid_pending(
            &config,
            &opening,
            &command,
            Some(&first)
        )
        .expect("the fixture call `admit_organizer_aid_pending` succeeds for the authored inputs"),
        first
    );
    let mut conflict = command.clone();
    conflict.nonce[0] ^= 1;
    assert_eq!(
        babylon_practice_contract::admit_organizer_aid_pending(
            &config,
            &opening,
            &conflict,
            Some(&first)
        ),
        Err(OrganizerError::Refused(
            OrganizerRefusal::PendingAidConflict
        ))
    );
    let mut stale = command.clone();
    stale.expected_period = 1;
    assert_eq!(
        babylon_practice_contract::admit_organizer_aid_pending(&config, &opening, &stale, None),
        Err(OrganizerError::Refused(OrganizerRefusal::StalePeriod))
    );
    let mut corrupt = first;
    corrupt.source_hash[0] ^= 1;
    assert_eq!(
        babylon_practice_contract::validate_organizer_aid_commitment(&config, &corrupt),
        Err(OrganizerError::InvalidCommitment)
    );
}

#[test]
fn missing_or_refused_receiving_capture_is_not_fallback_authorization() {
    let config = support::config();
    let opening = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the authored config admits an opening organizer state");
    assert_eq!(
        babylon_practice_contract::admit_organizer(
            &config,
            &opening,
            &support::command(&config, &opening, OrganizerChoice::LocalAid)
        ),
        Err(OrganizerError::Refused(OrganizerRefusal::AidUnavailable))
    );
    let mut config = captured();
    config.aid_bindings[0].receiving_consent = OrganizerGiftConsent::Refuse;
    let opening = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the authored config admits an opening organizer state");
    let command = support::command(&config, &opening, OrganizerChoice::LocalAid);
    let accepted = babylon_practice_contract::admit_organizer(&config, &opening, &command)
        .expect("receiving refusal is adjudicated per selected leg");
    let refused = support_for(
        &config,
        &accepted,
        1,
        OrganizerAidSupportStatus::TerminalFailure,
    );
    let next = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &opening,
        &support::facts(1, 160),
        Some(&accepted),
        &time(&config, 204, 8),
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[refused],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("refused food settles without political authority");
    assert_eq!(
        next.journal.aid_receipts[0].practice.outcome,
        OrganizerOutcome::NoQualifyingSupport
    );
    assert!(
        next.journal.aid_receipts[0].practice.time_use.is_empty(),
        "refused receiving never spends coordination time"
    );
}

#[test]
fn later_donor_scarcity_and_wrong_authority_do_not_create_practice_time() {
    let config = captured();
    let opening = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the authored config admits an opening organizer state");
    let mut cmd = support::command(&config, &opening, OrganizerChoice::LocalAid);
    cmd.authority_id = [99; 16];
    assert_eq!(
        babylon_practice_contract::admit_organizer_aid_pending(&config, &opening, &cmd, None),
        Err(OrganizerError::Refused(OrganizerRefusal::WrongAuthority))
    );
    let accepted = babylon_practice_contract::admit_organizer(
        &config,
        &opening,
        &support::command(&config, &opening, OrganizerChoice::LocalAid),
    )
    .expect("the fixture admits the organizer actor");
    let gift = babylon_practice_contract::organizer_aid_commitment(&config, &opening, &accepted)
        .expect("the authored aid commitment builds");
    let next = resolve_supported_aid(
        &config,
        &opening,
        &support::facts(1, 160),
        Some(&accepted),
        &time(&config, 201, 2),
    )
    .expect("the supported aid resolves");
    assert_eq!(
        next.journal
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .practice
            .outcome,
        OrganizerOutcome::InsufficientTime
    );
    assert_eq!(
        next.journal
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .practice
            .time_use
            .len(),
        0
    );
    assert_eq!(next.standing, opening.standing);
    babylon_practice_contract::validate_organizer_aid_commitment(&config, &gift)
        .expect("the authored fixture satisfies the rule");
}

#[test]
fn aid_receipt_cannot_be_retyped_into_automatic_contact_agreement() {
    let config = captured();
    let opening = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the authored config admits an opening organizer state");
    let accepted = babylon_practice_contract::admit_organizer(
        &config,
        &opening,
        &support::command(&config, &opening, OrganizerChoice::LocalAid),
    )
    .expect("the fixture admits the organizer actor");
    let next = resolve_supported_aid(
        &config,
        &opening,
        &support::facts(1, 160),
        Some(&accepted),
        &time(&config, 204, 8),
    )
    .expect("the supported aid resolves");
    let mut receipt = next
        .journal
        .aid_receipts
        .last()
        .expect("the fixture sequence is non-empty")
        .practice
        .clone();
    receipt.outcome = OrganizerOutcome::ContactCompleted;
    receipt.contact_product_id = Some([91; 32]);
    assert_eq!(
        babylon_practice_contract::validate_organizer_receipt(&receipt),
        Err(OrganizerError::InvalidState)
    );
}

pub(super) fn support_for(
    config: &OrganizerConfig,
    accepted: &OrganizerCommitment,
    period: u64,
    status: OrganizerAidSupportStatus,
) -> OrganizerAidSupport {
    let row = config
        .aid_bindings
        .iter()
        .find(|row| match accepted.command.choice {
            OrganizerChoice::LocalAid => row.kind == OrganizerAidKind::Local,
            OrganizerChoice::RemoteAid => row.kind == OrganizerAidKind::Remote,
            _ => false,
        })
        .expect("the fixture holds the searched element");
    let current = period == accepted.resolves_period;
    let granted = match status {
        OrganizerAidSupportStatus::Granted {
            granted_quantity, ..
        } => granted_quantity,
        _ => 0,
    };
    let dispatched = if current {
        match status {
            OrganizerAidSupportStatus::AwaitingDelivery => match accepted.command.allocation {
                babylon_practice_contract::OrganizerAllocation::Aid { food_quantity, .. } => {
                    food_quantity
                }
                _ => panic!("aid fixture requires selected food"),
            },
            _ => granted,
        }
    } else {
        0
    };
    OrganizerAidSupport {
        original_commitment_id: accepted.commitment_id,
        material_commitment_id: [88; 32],
        mandate_id: row.mandate_id,
        source_hash: row.source_hash,
        dispatch_period: accepted.resolves_period,
        period,
        recipient_principal_id: row.recipient_principal_id,
        good_id: [81; 32],
        unit_id: [82; 32],
        material_postings: OrganizerAidMaterialPostings {
            dispatched_quantity: dispatched,
            fulfillment_hours: dispatched * 2,
            payer_cash_granted_micros: 0,
            lost_quantity: 0,
        },
        status,
        cash_status: OrganizerAidCashStatus::NotRequested,
    }
}
fn resolve_supported_aid(
    config: &OrganizerConfig,
    opening: &OrganizerState,
    facts: &OrganizerWorkplaceFacts,
    accepted: Option<&OrganizerCommitment>,
    resources: &OrganizerPeriodTimeResources,
) -> Result<ResolvedOrganizerPeriod, OrganizerError> {
    let support = support_for(
        config,
        accepted.expect("the fixture audit returns the accepted value"),
        facts.period,
        OrganizerAidSupportStatus::Granted {
            granted_quantity: 1,
            household_consumed_quantity: 1,
            consumed_quantity: 1,
        },
    );
    babylon_practice_contract::resolve_organizer_period_with_time(
        config,
        opening,
        facts,
        accepted,
        resources,
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[support],
            collection: None,
            funds_micros: 0,
        },
    )
}

fn next_resources(config: &OrganizerConfig, period: u64) -> OrganizerPeriodTimeResources {
    let mut resources = time(config, 205, 8);
    resources.period = period;
    resources
}

pub(super) fn remote_pending() -> (
    OrganizerConfig,
    OrganizerCommitment,
    ResolvedOrganizerPeriod,
) {
    let config = captured();
    let opening = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the authored config admits an opening organizer state");
    let accepted = babylon_practice_contract::admit_organizer(
        &config,
        &opening,
        &support::command(&config, &opening, OrganizerChoice::RemoteAid),
    )
    .expect("the fixture admits the organizer actor");
    let support = support_for(
        &config,
        &accepted,
        1,
        OrganizerAidSupportStatus::AwaitingDelivery,
    );
    let next = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &opening,
        &support::facts(1, 160),
        Some(&accepted),
        &next_resources(&config, 1),
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[support],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the organizer period resolves with time");
    (config, accepted, next)
}

#[test]
fn remote_authorization_survives_then_attempts_after_real_grant_and_consumption() {
    let (config, accepted, pending) = remote_pending();
    assert_eq!(pending.pending_aid.len(), 1);
    assert_eq!(
        pending
            .journal
            .receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .outcome,
        OrganizerOutcome::AidScheduled
    );
    assert_eq!(
        pending
            .journal
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .practice
            .outcome,
        OrganizerOutcome::AidAwaitingSupport
    );
    assert_eq!(organizer_actual_time_uses(&pending, 1).count(), 0);
    let encoded = babylon_practice_contract::encode_organizer_state(&pending)
        .expect("the fixture value encodes to its canonical bytes");
    let restored = babylon_practice_contract::decode_organizer_state(&encoded)
        .expect("the canonical bytes decode into the declared type");
    assert_eq!(restored, pending.state);
    // A later ordinary command cannot re-admit the original stale gift.
    assert_eq!(
        babylon_practice_contract::admit_organizer(&config, &restored, &accepted.command),
        Err(OrganizerError::Refused(OrganizerRefusal::StalePeriod))
    );
    let support = support_for(
        &config,
        &accepted,
        2,
        OrganizerAidSupportStatus::Granted {
            granted_quantity: 2,
            household_consumed_quantity: 1,
            consumed_quantity: 1,
        },
    );
    let next = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &restored,
        &support::facts(2, 160),
        None,
        &next_resources(&config, 2),
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[support],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the organizer period resolves with time");
    assert_eq!(next.pending_aid.len(), 0);
    let row = next
        .journal
        .aid_receipts
        .last()
        .expect("the fixture sequence is non-empty");
    assert_eq!(row.authorization.gift.commitment, accepted);
    assert_eq!(row.authorization.dispatch_period, 1);
    assert_eq!(row.practice.period, 2);
    assert_eq!(row.practice.outcome, OrganizerOutcome::AidPracticeCompleted);
    assert!(row.practice.contact_product_id.is_none());
    assert_eq!(row.practice.observation_ids.len(), 0);
    assert!(
        next.journal
            .receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .standing_work
    );
    let later = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &next,
        &support::facts(3, 160),
        None,
        &next_resources(&config, 3),
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the organizer period resolves with time");
    assert!(
        later.journal.aid_receipts.is_empty(),
        "a resolved aid attempt is not repeated as a new period receipt"
    );
    assert_eq!(
        organizer_actual_time_uses(&later, 3).count(),
        later
            .journal
            .receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .time_use
            .len()
    );
}

#[test]
fn awaiting_surviving_freight_does_not_turn_ordinary_scarcity_into_aid_failure() {
    let (config, accepted, opening) = remote_pending();
    let support = support_for(
        &config,
        &accepted,
        2,
        OrganizerAidSupportStatus::AwaitingDelivery,
    );
    let mut resources = next_resources(&config, 2);
    for row in &mut resources.capacities {
        row.available = 0;
    }
    let next = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &opening,
        &support::facts(2, 160),
        None,
        &resources,
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[support],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the organizer period resolves with time");
    assert_eq!(
        next.journal
            .receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .outcome,
        OrganizerOutcome::InsufficientTime
    );
    assert_eq!(
        next.journal
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .practice
            .outcome,
        OrganizerOutcome::AidAwaitingSupport
    );
    assert_eq!(next.pending_aid, opening.pending_aid);
    assert_eq!(organizer_actual_time_uses(&next, 2).count(), 0);
}

#[test]
fn unshipped_or_granted_unconsumed_support_never_completes_and_retires_once() {
    for status in [
        OrganizerAidSupportStatus::TerminalFailure,
        OrganizerAidSupportStatus::Granted {
            granted_quantity: 2,
            household_consumed_quantity: 0,
            consumed_quantity: 0,
        },
    ] {
        let config = captured();
        let opening = babylon_practice_contract::initial_organizer_state(&config)
            .expect("the authored config admits an opening organizer state");
        let accepted = babylon_practice_contract::admit_organizer(
            &config,
            &opening,
            &support::command(&config, &opening, OrganizerChoice::LocalAid),
        )
        .expect("the fixture admits the organizer actor");
        let support = support_for(&config, &accepted, 1, status);
        let next = babylon_practice_contract::resolve_organizer_period_with_time(
            &config,
            &opening,
            &support::facts(1, 160),
            Some(&accepted),
            &next_resources(&config, 1),
            babylon_practice_contract::OrganizerMaterialSupport {
                aid: &[support],
                collection: None,
                funds_micros: 0,
            },
        )
        .expect("the organizer period resolves with time");
        assert_eq!(next.pending_aid.len(), 0);
        assert_eq!(
            next.journal
                .aid_receipts
                .last()
                .expect("the fixture sequence is non-empty")
                .practice
                .outcome,
            OrganizerOutcome::NoQualifyingSupport
        );
        assert_eq!(organizer_actual_time_uses(&next, 1).count(), 0);
        assert_eq!(
            next.agreements,
            babylon_practice_contract::reduce_organizer_products(
                &config,
                &opening,
                &support::facts(1, 160)
            )
            .expect("the organizer products aggregate")
            .agreements
        );
    }
}

#[test]
fn missing_foreign_duplicate_future_and_changed_support_fail_without_mutating_opening() {
    let (config, accepted, opening) = remote_pending();
    let before = opening.clone();
    let valid = support_for(
        &config,
        &accepted,
        2,
        OrganizerAidSupportStatus::Granted {
            granted_quantity: 1,
            household_consumed_quantity: 1,
            consumed_quantity: 1,
        },
    );
    assert_eq!(
        babylon_practice_contract::resolve_organizer_period_with_time(
            &config,
            &opening,
            &support::facts(2, 160),
            None,
            &next_resources(&config, 2),
            babylon_practice_contract::OrganizerMaterialSupport {
                aid: &[],
                collection: None,
                funds_micros: 0,
            }
        ),
        Err(OrganizerError::AidSupportMissing)
    );
    for invalid in 0..5 {
        let mut row = valid.clone();
        match invalid {
            0 => row.source_hash[0] ^= 1,
            1 => row.material_commitment_id[0] ^= 1,
            2 => row.good_id[0] ^= 1,
            3 => row.period = 3,
            _ => row.recipient_principal_id[0] ^= 1,
        }
        assert_eq!(
            babylon_practice_contract::resolve_organizer_period_with_time(
                &config,
                &opening,
                &support::facts(2, 160),
                None,
                &next_resources(&config, 2),
                babylon_practice_contract::OrganizerMaterialSupport {
                    aid: &[row],
                    collection: None,
                    funds_micros: 0,
                }
            ),
            Err(OrganizerError::AidSupportMismatch)
        );
    }
    assert_eq!(
        babylon_practice_contract::resolve_organizer_period_with_time(
            &config,
            &opening,
            &support::facts(2, 160),
            None,
            &next_resources(&config, 2),
            babylon_practice_contract::OrganizerMaterialSupport {
                aid: &[valid.clone(), valid],
                collection: None,
                funds_micros: 0,
            }
        ),
        Err(OrganizerError::AidSupportMissing)
    );
    assert_eq!(opening, before);
}

#[test]
fn delayed_partner_authority_tamper_and_third_pending_slot_refuse() {
    let (config, _accepted, opening) = remote_pending();
    let mut altered = opening.state.clone();
    altered.pending_aid[0].partner_authorization.authority_id = [99; 16];
    assert!(babylon_practice_contract::validate_organizer_pair(&config, &altered).is_err());
    let mut oversized = opening.state.clone();
    oversized.pending_aid = vec![opening.pending_aid[0].clone(); 3];
    assert_eq!(
        babylon_practice_contract::validate_organizer_state(&oversized),
        Err(OrganizerError::SizeLimit)
    );
    let fresh = support::command(&config, &opening, OrganizerChoice::RemoteAid);
    assert_eq!(
        babylon_practice_contract::admit_organizer(&config, &opening, &fresh),
        Err(OrganizerError::Refused(
            OrganizerRefusal::PendingAidConflict
        ))
    );
    let batch = babylon_practice_contract::organizer_resolved_action_batch(&config, &opening, None)
        .expect("the authored resolved batch builds");
    let delayed = batch
        .items
        .iter()
        .filter(|row| row.intent.practice_id == PracticeId::MutualAid)
        .collect::<Vec<_>>();
    assert!(
        delayed.is_empty(),
        "pending material authority must not submit another consumed gift input"
    );
}

#[test]
fn later_ordinary_work_precedes_aid_and_cannot_double_spend_actual_supply() {
    let (config, accepted, opening) = remote_pending();
    let mut resources = next_resources(&config, 2);
    let donor = resources
        .bindings
        .iter()
        .find(|row| row.contributor_id == 201)
        .expect("the fixture holds the searched element")
        .budget_id;
    resources
        .capacities
        .iter_mut()
        .find(|row| row.resource_id == donor)
        .expect("the fixture holds the searched element")
        .available = 10;
    let support = support_for(
        &config,
        &accepted,
        2,
        OrganizerAidSupportStatus::Granted {
            granted_quantity: 2,
            household_consumed_quantity: 1,
            consumed_quantity: 1,
        },
    );
    let next = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &opening,
        &support::facts(2, 160),
        None,
        &resources,
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[support],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the organizer period resolves with time");
    assert_eq!(
        next.journal
            .receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .hours_spent,
        config.contact_hours
    );
    assert_eq!(
        next.journal
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .practice
            .outcome,
        OrganizerOutcome::InsufficientTime
    );
    assert_eq!(next.pending_aid.len(), 0);
    assert_eq!(
        organizer_actual_time_uses(&next, 2)
            .filter(|row| row.contributor_id == 201)
            .map(|row| row.hours)
            .sum::<u64>(),
        config.contact_hours
    );
}

#[test]
fn independently_refused_delayed_practice_keeps_valid_grant_and_consumption_evidence() {
    let mut config = captured();
    config.aid_bindings[1].partner.policy = OrganizerPartnerPolicy::Refuse;
    let opening = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the authored config admits an opening organizer state");
    let accepted = babylon_practice_contract::admit_organizer(
        &config,
        &opening,
        &support::command(&config, &opening, OrganizerChoice::RemoteAid),
    )
    .expect("the fixture admits the organizer actor");
    let wait = support_for(
        &config,
        &accepted,
        1,
        OrganizerAidSupportStatus::AwaitingDelivery,
    );
    let dispatched = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &opening,
        &support::facts(1, 160),
        Some(&accepted),
        &next_resources(&config, 1),
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[wait],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the organizer period resolves with time");
    let granted = support_for(
        &config,
        &accepted,
        2,
        OrganizerAidSupportStatus::Granted {
            granted_quantity: 2,
            household_consumed_quantity: 1,
            consumed_quantity: 1,
        },
    );
    let next = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &dispatched,
        &support::facts(2, 160),
        None,
        &next_resources(&config, 2),
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: std::slice::from_ref(&granted),
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the organizer period resolves with time");
    let row = next
        .journal
        .aid_receipts
        .last()
        .expect("the fixture sequence is non-empty");
    assert_eq!(row.support, granted);
    assert_eq!(
        row.practice.outcome,
        OrganizerOutcome::AidPracticeUncompleted
    );
    assert_eq!(
        row.practice.partner_response,
        OrganizerPartnerResponse::Refused
    );
    assert!(!row
        .practice
        .time_use
        .iter()
        .any(|use_row| use_row.actor_id == 106));
    assert!(row.practice.contact_product_id.is_none());
    assert_eq!(next.pending_aid.len(), 0);
}

#[test]
fn product_reduction_can_carry_pending_authorization_but_cannot_be_saved_before_resolution() {
    let (config, _accepted, opening) = remote_pending();
    let reduced = babylon_practice_contract::reduce_organizer_products(
        &config,
        &opening,
        &support::facts(2, 160),
    )
    .expect("the organizer products aggregate");
    assert_eq!(reduced.pending_aid, opening.pending_aid);
    assert_eq!(
        babylon_practice_contract::validate_organizer_journal(
            &config,
            &reduced,
            &support::journal_of(&reduced.journal),
        ),
        Err(OrganizerError::InvalidState)
    );
}

#[test]
fn dropped_aid_resolution_period_is_refused_by_the_window_chain() {
    let (config, accepted, first) = remote_pending();
    let waiting = support_for(
        &config,
        &accepted,
        2,
        OrganizerAidSupportStatus::AwaitingDelivery,
    );
    let second = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &first,
        &support::facts(2, 160),
        None,
        &next_resources(&config, 2),
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[waiting],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the second waiting period resolves");
    let granted = support_for(
        &config,
        &accepted,
        3,
        OrganizerAidSupportStatus::Granted {
            granted_quantity: 2,
            household_consumed_quantity: 1,
            consumed_quantity: 1,
        },
    );
    let third = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &second,
        &support::facts(3, 160),
        None,
        &next_resources(&config, 3),
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[granted],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the terminal period resolves");
    let mut complete = OrganizerPeriodJournal::empty();
    for entries in [&first.journal, &second.journal, &third.journal] {
        complete
            .append(entries.clone())
            .expect("the resolved periods extend the window");
    }
    babylon_practice_contract::validate_organizer_journal(&config, &third.state, &complete)
        .expect("the complete consecutive chain validates");
    let mut dropped = OrganizerPeriodJournal::empty();
    for entries in [&first.journal, &third.journal] {
        dropped
            .append(entries.clone())
            .expect("the shortened window is still ordered");
    }
    assert_eq!(
        babylon_practice_contract::validate_organizer_journal(&config, &third.state, &dropped),
        Err(OrganizerError::InvalidState),
        "a silently dropped resolution period must refuse, not collapse the chain"
    );
}

fn organizer_actual_time_uses(
    period_state: &ResolvedOrganizerPeriod,
    _period: u64,
) -> impl Iterator<Item = &OrganizerTimeUse> {
    babylon_practice_contract::organizer_period_receipts(&period_state.journal)
        .flat_map(|row| row.time_use.iter())
}

#[test]
fn pending_original_date_and_nonce_cannot_be_rewritten_as_current_admission() {
    let (config, accepted, opening) = remote_pending();
    let before = opening.clone();
    for changed in 0..3 {
        let mut forged = opening.state.clone();
        let original = &mut forged.pending_aid[0].gift.commitment;
        match changed {
            0 => original.command.expected_period = opening.period,
            1 => original.command.nonce[0] ^= 1,
            _ => original.commitment_id[0] ^= 1,
        }
        assert!(
            babylon_practice_contract::organizer_resolved_action_batch(&config, &forged, None)
                .is_err()
        );
        assert!(babylon_practice_contract::encode_organizer_state(&forged).is_err());
    }
    assert_eq!(opening, before);
    assert_eq!(opening.pending_aid[0].gift.commitment, accepted);
}

#[test]
fn cutting_real_support_with_unrelated_free_time_blocks_delayed_completion() {
    let (config, accepted, opening) = remote_pending();
    for status in [
        OrganizerAidSupportStatus::TerminalFailure,
        OrganizerAidSupportStatus::Granted {
            granted_quantity: 2,
            household_consumed_quantity: 0,
            consumed_quantity: 0,
        },
    ] {
        let support = support_for(&config, &accepted, 2, status);
        let next = babylon_practice_contract::resolve_organizer_period_with_time(
            &config,
            &opening,
            &support::facts(2, 160),
            None,
            &next_resources(&config, 2),
            babylon_practice_contract::OrganizerMaterialSupport {
                aid: &[support],
                collection: None,
                funds_micros: 0,
            },
        )
        .expect("the organizer period resolves with time");
        let row = next
            .journal
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty");
        assert_eq!(row.practice.outcome, OrganizerOutcome::NoQualifyingSupport);
        assert_eq!(row.practice.time_use.len(), 0);
        assert_eq!(next.pending_aid.len(), 0);
        // Ordinary authorized standing work still ran; it is not aid completion.
        assert!(
            next.journal
                .receipts
                .last()
                .expect("the fixture sequence is non-empty")
                .standing_work
        );
    }
}

#[test]
fn current_aid_support_requires_actual_postings_and_exact_decimal_money() {
    let (_, _, pending) = remote_pending();
    let mut entries = serde_json::to_value(&pending.journal).expect("the value serializes to JSON");
    entries["aid_receipts"][0]["support"]
        .as_object_mut()
        .expect("the JSON fixture field is an object")
        .remove("material_postings");
    assert!(serde_json::from_value::<OrganizerPeriodJournalEntries>(entries).is_err());

    let mut support = serde_json::to_value(&pending.journal.aid_receipts[0].support)
        .expect("the value serializes to JSON");
    support["material_postings"] = serde_json::json!({
        "dispatched_quantity": 1,
        "fulfillment_hours": 2,
        "payer_cash_granted_micros": "9007199254740993",
        "lost_quantity": 0
    });
    let decoded: OrganizerAidSupport =
        serde_json::from_value(support.clone()).expect("the JSON value matches the declared type");
    assert_eq!(
        serde_json::to_value(decoded).expect("the value serializes to JSON"),
        support
    );
    for invalid in [
        serde_json::json!(0),
        serde_json::json!("-1"),
        serde_json::json!("-0"),
        serde_json::json!("+0"),
        serde_json::json!("01"),
        serde_json::json!("1.0"),
        serde_json::json!("170141183460469231731687303715884105728"),
    ] {
        let mut malformed = support.clone();
        malformed["material_postings"]["payer_cash_granted_micros"] = invalid;
        assert!(serde_json::from_value::<OrganizerAidSupport>(malformed).is_err());
    }
}

#[test]
fn later_support_cannot_repeat_dispatch_postings_or_foreign_actor_authority() {
    let (config, accepted, opening) = remote_pending();
    let valid = support_for(
        &config,
        &accepted,
        2,
        OrganizerAidSupportStatus::Granted {
            granted_quantity: 1,
            household_consumed_quantity: 1,
            consumed_quantity: 1,
        },
    );
    for (field, value) in [
        ("dispatched_quantity", serde_json::json!(1)),
        ("fulfillment_hours", serde_json::json!(1)),
        ("payer_cash_granted_micros", serde_json::json!("3")),
    ] {
        let mut row = serde_json::to_value(&valid).expect("the value serializes to JSON");
        row["material_postings"][field] = value;
        let row: OrganizerAidSupport =
            serde_json::from_value(row).expect("the JSON value matches the declared type");
        assert_eq!(
            babylon_practice_contract::resolve_organizer_period_with_time(
                &config,
                &opening,
                &support::facts(2, 160),
                None,
                &next_resources(&config, 2),
                babylon_practice_contract::OrganizerMaterialSupport {
                    aid: &[row],
                    collection: None,
                    funds_micros: 0,
                }
            ),
            Err(OrganizerError::AidSupportMismatch)
        );
    }
    let mut foreign = opening.state.clone();
    foreign.pending_aid[0].gift.donor_actor_id = config.aid_bindings[0].partner.actor_id;
    assert!(babylon_practice_contract::validate_organizer_pair(&config, &foreign).is_err());
    assert_eq!(opening.pending_aid[0].gift.commitment, accepted);
}

#[test]
fn current_organizer_refuses_prior_schema_even_without_aid() {
    assert_eq!(ORGANIZER_SCHEMA_VERSION, 12);
    let mut prior = support::config();
    prior.schema_version = 6;
    assert_eq!(
        babylon_practice_contract::validate_organizer_config(&prior),
        Err(OrganizerError::UnsupportedSchema)
    );
    let mut config_bytes = b"babylon.organizer-config.v6\0".to_vec();
    config_bytes.extend_from_slice(
        &serde_json::to_vec(&prior).expect("the value serializes to canonical JSON bytes"),
    );
    assert!(babylon_practice_contract::decode_organizer_config(&config_bytes).is_err());
    let mut state = babylon_practice_contract::initial_organizer_state(&support::config())
        .expect("the authored config admits an opening organizer state");
    state.schema_version = 6;
    let mut state_bytes = b"babylon.organizer-state.v4\0".to_vec();
    state_bytes.extend_from_slice(
        &serde_json::to_vec(&state).expect("the value serializes to canonical JSON bytes"),
    );
    assert!(babylon_practice_contract::decode_organizer_state(&state_bytes).is_err());
}

pub(super) fn captured_collection() -> OrganizerConfig {
    let mut config = captured();
    config.collection = Some(OrganizerCollectionMandate {
        mandate_id: [93; 32],
        source_hash: [94; 32],
        actor_id: 101,
        contributor_id: 201,
        household_principal_id: [201; 32],
        organization_account_id: [96; 32],
        social_class_target: [98; 32],
        labor_unit_id: babylon_practice_contract::organizer_time_unit_id().as_bytes(),
        cash_consent: OrganizerGiftConsent::Accept,
        initial_cash_micros: 2,
        maximum_cash_micros: 2,
        protected_cash_floor_micros: 0,
        collection_hours: 2,
    });
    config
}

#[test]
fn collection_allocation_binds_exact_target_to_admission_and_commitment() {
    let config = captured_collection();
    let state = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the captured organizer opens");
    let make = |target: &str| {
        let mut wire =
            serde_json::to_value(support::command(&config, &state, OrganizerChoice::Collect))
                .expect("the command serializes");
        wire["allocation"] = serde_json::json!({"collection":{"target_cash_micros":target}});
        serde_json::from_value::<OrganizerCommand>(wire)
    };
    let one = make("1").expect("a selected positive target decodes");
    let two = make("2").expect("a selected target equal to the cap decodes");
    let first = babylon_practice_contract::admit_organizer(&config, &state, &one)
        .expect("a target below the captured cap admits");
    let second = babylon_practice_contract::admit_organizer(&config, &state, &two)
        .expect("the captured cap admits");
    assert_eq!(first.command.nonce, second.command.nonce);
    assert_ne!(first.commitment_id, second.commitment_id);
    let first_intent =
        babylon_practice_contract::organizer_practice_intent(&config, &state, &first)
            .expect("the first collection has an authenticated action");
    let second_intent =
        babylon_practice_contract::organizer_practice_intent(&config, &state, &second)
            .expect("the second collection has an authenticated action");
    assert_ne!(
        babylon_practice_contract::encode_practice_intent(&first_intent)
            .expect("first action encodes"),
        babylon_practice_contract::encode_practice_intent(&second_intent)
            .expect("second action encodes"),
        "the actual consumed action input must bind the selected target"
    );
    assert_eq!(
        babylon_practice_contract::admit_organizer(&config, &state, &one),
        Ok(first.clone())
    );
    let mut changed = first;
    changed.command = two;
    assert_eq!(
        babylon_practice_contract::validate_organizer_commitment(&changed),
        Err(OrganizerError::InvalidCommitment)
    );
    for target in ["0", "3", "170141183460469231731687303715884105727"] {
        let command = make(target).expect("nonnegative exact money decodes before cap admission");
        assert_eq!(
            babylon_practice_contract::admit_organizer(&config, &state, &command),
            Err(OrganizerError::Refused(OrganizerRefusal::InvalidCommand))
        );
    }
    for target in ["-1", "170141183460469231731687303715884105728", "01", "1.0"] {
        assert!(
            make(target).is_err(),
            "noncanonical or out-of-range money must reject: {target}"
        );
    }
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one scenario asserts the whole capture-to-resolution chain; splitting it would duplicate the fixture setup"
)]
fn collection_ack_does_not_recharge_material_time_before_delayed_aid() {
    let config = captured_collection();
    let first = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the authored config admits an opening organizer state");
    let gift = babylon_practice_contract::admit_organizer(
        &config,
        &first,
        &support::command(&config, &first, OrganizerChoice::RemoteAid),
    )
    .expect("the fixture admits the organizer actor");
    let waiting = support_for(
        &config,
        &gift,
        1,
        OrganizerAidSupportStatus::AwaitingDelivery,
    );
    let pending = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &first,
        &support::facts(1, 160),
        Some(&gift),
        &next_resources(&config, 1),
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[waiting],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the organizer period resolves with time");
    let accepted = babylon_practice_contract::admit_organizer(
        &config,
        &pending,
        &support::command(&config, &pending, OrganizerChoice::Collect),
    )
    .expect("the fixture admits the organizer actor");
    let grant = support_for(
        &config,
        &gift,
        2,
        OrganizerAidSupportStatus::Granted {
            granted_quantity: 2,
            household_consumed_quantity: 1,
            consumed_quantity: 1,
        },
    );
    // Three hours are supplied AFTER material consumed two collection hours.
    // Double-debiting those two makes real three-hour later coordination fail.
    let mut resources = next_resources(&config, 2);
    resources
        .capacities
        .iter_mut()
        .find(|row| row.resource_id.as_bytes() == [201; 32])
        .expect("the fixture holds the searched element")
        .available = 3;
    let mut bytes = b"babylon.collection-household-contribution.v1\0".to_vec();
    bytes.extend_from_slice(&accepted.commitment_id);
    bytes.extend_from_slice(&[93; 32]);
    for value in [2_u64, 101, 201] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    bytes.extend_from_slice(&[201; 32]);
    bytes.extend_from_slice(&babylon_practice_contract::organizer_time_unit_id().as_bytes());
    let fact = OrganizerCollectionFact {
        period: 2,
        admitted_period: 1,
        original_commitment_id: accepted.commitment_id,
        command_nonce: accepted.command.nonce,
        mandate_id: [93; 32],
        source_hash: [94; 32],
        actor_id: 101,
        contributor_id: 201,
        household_principal_id: [201; 32],
        organization_account_id: [96; 32],
        labor_unit_id: babylon_practice_contract::organizer_time_unit_id().as_bytes(),
        requested_cash_micros: 2,
        collected_cash_micros: 2,
        performed_hours: 2,
        outcome: OrganizerCollectionOutcome::Collected,
        transfer_ordinal: Some(0),
        contribution_use_id: babylon_kernel::content_digest::sha256_of(&bytes),
    };
    let next = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &pending,
        &support::facts(2, 160),
        Some(&accepted),
        &resources,
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: std::slice::from_ref(&grant),
            collection: Some(&fact),
            funds_micros: 0,
        },
    )
    .expect("the organizer period resolves with time");
    assert_eq!(next.journal.collection_receipts.len(), 1);
    assert_eq!(next.journal.collection_receipts[0].commitment, accepted);
    assert_eq!(
        next.journal
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .practice
            .outcome,
        OrganizerOutcome::AidPracticeCompleted
    );
    assert_eq!(
        next.journal
            .aid_receipts
            .last()
            .expect("the fixture sequence is non-empty")
            .practice
            .hours_spent,
        3
    );
    assert_eq!(next.journal.collection_receipts[0].practice.hours_spent, 2);
    assert_eq!(next.agreements, pending.agreements);
    for field in [0_u8, 1, 2, 3] {
        let mut changed = fact.clone();
        match field {
            0 => changed.original_commitment_id = [3; 32],
            1 => changed.command_nonce = [9; 16],
            2 => changed.contribution_use_id = [4; 32],
            _ => changed.actor_id = 102,
        }
        assert!(
            babylon_practice_contract::resolve_organizer_period_with_time(
                &config,
                &pending,
                &support::facts(2, 160),
                Some(&accepted),
                &resources,
                babylon_practice_contract::OrganizerMaterialSupport {
                    aid: std::slice::from_ref(&grant),
                    collection: Some(&changed),
                    funds_micros: 0,
                }
            )
            .is_err()
        );
    }
    assert_eq!(pending.pending_aid.len(), 1);
}

#[test]
fn independent_aid_allocation_requires_complete_selected_legs() {
    let config = captured();
    let opening =
        babylon_practice_contract::initial_organizer_state(&config).expect("valid capture");
    let command = support::command(&config, &opening, OrganizerChoice::LocalAid);
    let mut raw = serde_json::to_value(&command).expect("command serializes");
    let mut commitments = std::collections::BTreeSet::new();
    let mut actions = std::collections::BTreeSet::new();
    for (food, cash) in [(0, "7"), (2, "0"), (1, "9")] {
        raw["allocation"] =
            serde_json::json!({"aid": {"food_quantity": food, "cash_micros": cash}});
        let selected: OrganizerCommand =
            serde_json::from_value(raw.clone()).expect("independent aid allocation is supported");
        let accepted = babylon_practice_contract::admit_organizer(&config, &opening, &selected)
            .expect("selected legs admit");
        assert!(commitments.insert(accepted.commitment_id));
        let batch = babylon_practice_contract::organizer_action_batch(
            &config,
            &opening,
            Some(&accepted),
            ReplaySessionId::try_from("independent-aid-amounts").expect("session"),
        )
        .expect("selected consumed action");
        assert!(
            actions.insert(batch.canonical_bytes().to_vec()),
            "both selected amounts bind consumed action identity"
        );
    }
    assert_eq!(commitments.len(), 3);
    assert_eq!(actions.len(), 3);
}

#[test]
fn independent_aid_allocation_rejects_missing_zero_and_wrong_variant() {
    let config = captured();
    let opening =
        babylon_practice_contract::initial_organizer_state(&config).expect("valid capture");
    let command = support::command(&config, &opening, OrganizerChoice::LocalAid);
    let mut raw = serde_json::to_value(&command).expect("command serializes");
    raw["allocation"] = serde_json::json!("none");
    let empty: OrganizerCommand =
        serde_json::from_value(raw.clone()).expect("explicit None parses");
    assert!(
        babylon_practice_contract::admit_organizer(&config, &opening, &empty).is_err(),
        "aid cannot silently use a fixed allocation"
    );
    for allocation in [
        serde_json::json!({"aid": {"food_quantity": 0, "cash_micros": "0"}}),
        serde_json::json!({"aid": {"food_quantity": 1, "cash_micros": "-1"}}),
        serde_json::json!({"aid": {"food_quantity": 5, "cash_micros": "0"}}),
        serde_json::json!({"aid": {"food_quantity": 0, "cash_micros": "1450000001"}}),
        serde_json::json!({"aid": {"food_quantity": 1}}),
        serde_json::json!({"aid": {"cash_micros": "1"}}),
    ] {
        raw["allocation"] = allocation;
        assert!(
            serde_json::from_value::<OrganizerCommand>(raw.clone()).map_or(true, |candidate| {
                babylon_practice_contract::admit_organizer(&config, &opening, &candidate).is_err()
            }),
            "invalid allocation must refuse"
        );
    }
}

#[test]
fn independent_cash_first_retains_one_response_through_delayed_food_restart() {
    for (policy, hours, outcome) in [
        (
            OrganizerPartnerPolicy::Participate,
            8,
            OrganizerOutcome::AidPracticeCompleted,
        ),
        (
            OrganizerPartnerPolicy::Refuse,
            8,
            OrganizerOutcome::AidPracticeUncompleted,
        ),
        (
            OrganizerPartnerPolicy::NoResponse,
            8,
            OrganizerOutcome::AidPracticeUncompleted,
        ),
        (
            OrganizerPartnerPolicy::Participate,
            0,
            OrganizerOutcome::InsufficientTime,
        ),
    ] {
        for consumed_quantity in [0, 1] {
            retained_cash_response(policy, hours, outcome, consumed_quantity);
        }
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "one retained-response control follows original identity through thirteen periods, pruning and cold restart"
)]
fn retained_cash_response(
    policy: OrganizerPartnerPolicy,
    recipient_hours: u64,
    outcome: OrganizerOutcome,
    consumed_quantity: u64,
) {
    let mut config = captured();
    config.aid_bindings[1].partner.policy = policy;
    let opening =
        babylon_practice_contract::initial_organizer_state(&config).expect("valid capture");
    let mut command = support::command(&config, &opening, OrganizerChoice::RemoteAid);
    command.allocation = babylon_practice_contract::OrganizerAllocation::Aid {
        food_quantity: 2,
        cash_micros: 7,
    };
    let accepted = babylon_practice_contract::admit_organizer(&config, &opening, &command)
        .expect("selected mixed gift");
    let mut dispatch = support_for(
        &config,
        &accepted,
        1,
        OrganizerAidSupportStatus::AwaitingDelivery,
    );
    dispatch.cash_status = OrganizerAidCashStatus::Granted;
    dispatch.material_postings.payer_cash_granted_micros = 7;
    let first = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &opening,
        &support::facts(1, 160),
        Some(&accepted),
        &time(&config, 205, recipient_hours),
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[dispatch],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("cash qualifies while food is pending");
    assert_eq!(first.pending_aid.len(), 1);
    let response = first.pending_aid[0]
        .response
        .clone()
        .expect("first qualifying close retains response");
    assert_eq!(response.outcome, outcome);
    assert_eq!(
        response.hours_spent,
        if outcome == OrganizerOutcome::InsufficientTime {
            0
        } else {
            3
        }
    );
    let mut missing_response = first.state.clone();
    missing_response.pending_aid[0].response = None;
    assert!(
        babylon_practice_contract::encode_organizer_state(&missing_response).is_err(),
        "settled cash cannot lose its response on reopen"
    );
    let bytes = babylon_practice_contract::encode_organizer_state(&first.state)
        .expect("pending state encodes");
    let mut restored =
        babylon_practice_contract::decode_organizer_state(&bytes).expect("pending state reopens");
    let mut journal = OrganizerPeriodJournal::empty();
    journal
        .append(first.journal.clone())
        .expect("dispatch history");
    for period in 2..=12 {
        let mut waiting = support_for(
            &config,
            &accepted,
            period,
            OrganizerAidSupportStatus::AwaitingDelivery,
        );
        waiting.cash_status = OrganizerAidCashStatus::Granted;
        let continued = babylon_practice_contract::resolve_organizer_period_with_time(
            &config,
            &restored,
            &support::facts(period, 160),
            None,
            &next_resources(&config, period),
            babylon_practice_contract::OrganizerMaterialSupport {
                aid: &[waiting],
                collection: None,
                funds_micros: 0,
            },
        )
        .expect("long pending close");
        assert_eq!(continued.pending_aid[0].response.as_ref(), Some(&response));
        assert_eq!(continued.journal.aid_receipts[0].practice.hours_spent, 0);
        journal
            .append(continued.journal.clone())
            .expect("pending history");
        babylon_practice_contract::validate_organizer_journal(&config, &continued.state, &journal)
            .expect("original dispatch remains authoritative beyond recent view rows");
        restored = babylon_practice_contract::decode_organizer_state(
            &babylon_practice_contract::encode_organizer_state(&continued.state)
                .expect("pending bytes"),
        )
        .expect("cold pending state");
    }
    let mut arrival = support_for(
        &config,
        &accepted,
        13,
        OrganizerAidSupportStatus::Granted {
            granted_quantity: 1,
            household_consumed_quantity: consumed_quantity,
            consumed_quantity,
        },
    );
    arrival.cash_status = OrganizerAidCashStatus::Granted;
    let second = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &restored,
        &support::facts(13, 160),
        None,
        &next_resources(&config, 13),
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[arrival],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("later food retains the original response");
    journal
        .append(second.journal.clone())
        .expect("terminal history");
    babylon_practice_contract::validate_organizer_journal(&config, &second.state, &journal)
        .expect("complete original response chain");
    assert!(
        second.pending_aid.is_empty(),
        "both material legs and response are terminal"
    );
    let final_row = &second.journal.aid_receipts[0];
    assert_eq!(final_row.authorization.response.as_ref(), Some(&response));
    assert_eq!(
        final_row
            .authorization
            .dispatch_support
            .material_postings
            .payer_cash_granted_micros,
        7
    );
    assert_eq!(
        final_row.practice.outcome,
        OrganizerOutcome::AidResponseRetained
    );
    assert_eq!(final_row.practice.hours_spent, 0);
    assert!(
        final_row.practice.time_use.is_empty(),
        "later delivery cannot charge another coordination attempt"
    );
}

#[test]
fn disclosed_aid_partner_survives_pending_freight_and_withheld_reports() {
    let (config, _, pending) = remote_pending();
    let opening = babylon_practice_contract::initial_organizer_state(&config).expect("opening");
    let mut journal = babylon_practice_contract::OrganizerPeriodJournal::empty();
    let before = babylon_practice_contract::organizer_view(
        &config,
        &opening,
        &journal,
        config.controlled_actor_id,
    )
    .expect("known opening partners");
    journal.append(pending.journal).expect("dated evidence");
    let after = babylon_practice_contract::organizer_view(
        &config,
        &pending.state,
        &journal,
        config.controlled_actor_id,
    )
    .expect("known pending partners");
    assert_eq!(before.aid_partners.len(), 2);
    assert_eq!(after.aid_partners, before.aid_partners);
    assert_eq!((before.aid_options.len(), after.aid_options.len()), (2, 1));
    assert!(after.observations.iter().all(|o| after
        .aid_partners
        .iter()
        .all(|p| p.actor_id != o.subject_id)));
}

#[test]
fn receiving_and_practice_do_not_authorize_unshared_topics_or_relabel_evidence() {
    use babylon_practice_contract::{OrganizerPartnerFacts, OrganizerReportCommodity};
    let mut config = captured();
    let food = OrganizerReportCommodity {
        good_id: [4; 32],
        unit_id: [5; 32],
        label: "Food".into(),
        unit_label: "parcel".into(),
    };
    let opening = OrganizerPartnerFacts::OpeningAssessment {
        commodity: food.clone(),
        opening_stock: 2,
        required: 4,
    };
    let time = OrganizerPartnerFacts::ParticipationTime {
        labor_unit: [6; 32],
        attended: 4,
        protected: 2,
        unpaid: 1,
        contributed: 1,
        remaining: 2,
    };
    let actor = config.aid_bindings[0].partner.actor_id;
    assert!(
        babylon_practice_contract::partner_observation(&config, actor, 0, 0, opening.clone())
            .is_err()
    );
    assert!(
        babylon_practice_contract::partner_observation(&config, actor, 1, 1, time.clone()).is_err()
    );
    config.aid_bindings[0].report_sharing.food.push(food);
    let evidence =
        babylon_practice_contract::partner_observation(&config, actor, 0, 0, opening.clone())
            .expect("explicit food sharing");
    assert!(
        babylon_practice_contract::partner_observation(&config, actor, 1, 1, time.clone()).is_err()
    );
    assert!(babylon_practice_contract::partner_observation(
        &config,
        config.aid_bindings[1].partner.actor_id,
        0,
        0,
        opening
    )
    .is_err());
    config.initial_observations.push(evidence);
    assert!(babylon_practice_contract::initial_organizer_state(&config).is_ok());
    config.initial_observations[0].subject_id = config.aid_bindings[1].partner.actor_id;
    assert!(babylon_practice_contract::initial_organizer_state(&config).is_err());
    config.aid_bindings[0]
        .report_sharing
        .participation_time
        .push([6; 32]);
    let delayed =
        babylon_practice_contract::partner_observation(&config, actor, 1, 3, time.clone())
            .expect("independent time sharing");
    assert_eq!((delayed.observed_period, delayed.acquired_period), (1, 3));
    assert!(babylon_practice_contract::partner_observation(&config, actor, 1, 0, time).is_err());
}

fn dated_report_config() -> OrganizerConfig {
    let mut config = captured();
    let commodity = babylon_practice_contract::OrganizerReportCommodity {
        good_id: [4; 32],
        unit_id: [5; 32],
        label: "Food".into(),
        unit_label: "parcel".into(),
    };
    for binding in &mut config.aid_bindings {
        binding.report_sharing.food.push(commodity.clone());
    }
    config
}

fn dated_food(
    config: &OrganizerConfig,
    partner: usize,
    observed: u64,
    acquired: u64,
    stock: u64,
) -> OrganizerObservation {
    use babylon_practice_contract::OrganizerPartnerFacts;
    let binding = &config.aid_bindings[partner];
    let commodity = binding.report_sharing.food[0].clone();
    let facts = if observed == 0 {
        OrganizerPartnerFacts::OpeningAssessment {
            commodity,
            opening_stock: stock,
            required: 3,
        }
    } else {
        OrganizerPartnerFacts::FoodProvision {
            commodity,
            required: 3,
            consumed: 2,
            unmet: 1,
            closing: stock,
            purchased: 1,
            settled_micros: 4,
        }
    };
    babylon_practice_contract::partner_observation(
        config,
        binding.partner.actor_id,
        observed,
        acquired,
        facts,
    )
    .expect("dated permitted report")
}

#[test]
fn captured_topic_labels_and_nested_services_obey_organizer_bounds() {
    let mut config = dated_report_config();
    for invalid in ["one\ntwo".to_owned(), " ".to_owned(), "x".repeat(513)] {
        config.aid_bindings[0].report_sharing.food[0].unit_label = invalid;
        assert_eq!(
            babylon_practice_contract::validate_organizer_config(&config),
            Err(OrganizerError::InvalidConfig)
        );
    }
    let sharing = &mut config.aid_bindings[0].report_sharing;
    sharing.food[0].unit_label = "parcel".into();
    let template = sharing.food[0].clone();
    sharing.essential_services = (1..=65_537_u64)
        .map(|id| {
            let mut commodity = template.clone();
            commodity.good_id = [0; 32];
            commodity.good_id[24..].copy_from_slice(&id.to_be_bytes());
            commodity
        })
        .collect();
    assert_eq!(
        babylon_practice_contract::validate_organizer_config(&config),
        Err(OrganizerError::InvalidConfig)
    );
    config.aid_bindings[0]
        .report_sharing
        .essential_services
        .pop()
        .expect("single excess service");
    babylon_practice_contract::validate_organizer_config(&config)
        .expect("exact contract collection bound");
}

#[test]
fn dated_opening_refuses_conflicting_captured_stock() {
    let mut config = dated_report_config();
    config.initial_observations = vec![
        dated_food(&config, 0, 0, 0, 2),
        dated_food(&config, 0, 0, 0, 3),
    ];
    assert_eq!(
        babylon_practice_contract::validate_organizer_config(&config),
        Err(OrganizerError::InvalidConfig)
    );
}

// Frame the typed payload independently of either validating encoder.
fn journal_frame(domain_with_nul: &[u8], body: &impl serde::Serialize) -> Vec<u8> {
    let mut bytes = domain_with_nul.to_vec();
    serde_json::to_writer(&mut bytes, body).expect("typed evidence serializes");
    bytes
}

#[test]
fn dated_completed_refuses_conflict_within_and_across_acquisitions() {
    let config = dated_report_config();
    let mut state = babylon_practice_contract::initial_organizer_state(&config).expect("opening");
    let first = dated_food(&config, 0, 1, 1, 3);
    let mut entry = OrganizerPeriodJournalEntries::new(1);
    entry.observations = vec![first, dated_food(&config, 0, 1, 1, 4)];
    assert_eq!(
        babylon_practice_contract::validate_organizer_period_entries(&config, &entry),
        Err(OrganizerError::InvalidState)
    );
    entry.observations.pop();
    let mut journal = OrganizerPeriodJournal {
        periods: vec![entry, OrganizerPeriodJournalEntries::new(2)],
    };
    state.period = 2;
    journal.periods[1]
        .observations
        .push(dated_food(&config, 0, 1, 2, 3));
    journal.periods[1]
        .observations
        .push(dated_food(&config, 0, 2, 2, 4));
    assert!(
        babylon_practice_contract::validate_organizer_journal(&config, &state, &journal).is_ok()
    );
    let domain = b"babylon.organizer-journal.v5\0";
    let valid_bytes = journal_frame(domain, &journal);
    let decoded = babylon_practice_contract::decode_organizer_journal(&config, &valid_bytes)
        .expect("identical reacquired P1 facts and independent P2 facts");
    assert_eq!(decoded, journal);
    assert_eq!(
        babylon_practice_contract::encode_organizer_journal(&config, &decoded)
            .expect("valid journal re-encodes"),
        valid_bytes
    );
    journal.periods[1].observations[0] = dated_food(&config, 0, 1, 2, 4);
    let conflicting_bytes = journal_frame(domain, &journal);
    let failures = [
        babylon_practice_contract::validate_organizer_journal(&config, &state, &journal).err(),
        babylon_practice_contract::encode_organizer_journal(&config, &journal).err(),
        babylon_practice_contract::decode_organizer_journal(&config, &conflicting_bytes).err(),
    ];
    assert_eq!(failures, [Some(OrganizerError::InvalidState); 3]);
}

#[test]
fn dated_period_codec_compares_reacquired_opening_assessment_with_captured_seed() {
    let mut config = dated_report_config();
    config.initial_observations = vec![dated_food(&config, 0, 0, 0, 3)];
    let mut entry = OrganizerPeriodJournalEntries::new(2);
    entry.observations.push(dated_food(&config, 0, 0, 2, 3));
    let domain = b"babylon.organizer-period-entries.v5\0";
    let valid_bytes = journal_frame(domain, &entry);
    let decoded = babylon_practice_contract::decode_organizer_period_entries(&config, &valid_bytes)
        .expect("reacquired opening assessment agrees with its seed");
    assert_eq!(decoded, entry);
    assert_eq!(
        babylon_practice_contract::encode_organizer_period_entries(&config, &decoded)
            .expect("valid period re-encodes"),
        valid_bytes
    );
    entry.observations[0] = dated_food(&config, 0, 0, 2, 4);
    let conflicting_bytes = journal_frame(domain, &entry);
    let failures = [
        babylon_practice_contract::validate_organizer_period_entries(&config, &entry).err(),
        babylon_practice_contract::encode_organizer_period_entries(&config, &entry).err(),
        babylon_practice_contract::decode_organizer_period_entries(&config, &conflicting_bytes)
            .err(),
    ];
    assert_eq!(failures, [Some(OrganizerError::InvalidState); 3]);
}

#[test]
fn dated_opening_authority_is_exact_even_without_period_journal() {
    let mut config = dated_report_config();
    config.initial_observations = vec![dated_food(&config, 0, 0, 0, 3)];
    let state = babylon_practice_contract::initial_organizer_state(&config).expect("opening");
    let mut missing = state.clone();
    missing.learned_authority_index.clear();
    assert!(babylon_practice_contract::validate_organizer_journal(
        &config,
        &missing,
        &OrganizerPeriodJournal::empty()
    )
    .is_err());
    let mut other = config.clone();
    other.initial_observations = vec![dated_food(&other, 0, 0, 0, 4)];
    let changed = babylon_practice_contract::initial_organizer_state(&other)
        .expect("different lawful capture");
    assert!(babylon_practice_contract::validate_organizer_pair(&config, &changed).is_err());
    assert!(babylon_practice_contract::validate_organizer_pair(&config, &state).is_ok());
}

#[test]
fn dated_retention_keeps_two_latest_distinct_observed_periods_after_delayed_acquisition() {
    let config = dated_report_config();
    let mut state = babylon_practice_contract::initial_organizer_state(&config).expect("opening");
    let mut journal = OrganizerPeriodJournal::empty();
    for period in 1..=21 {
        state.period = period;
        let mut row = OrganizerPeriodJournalEntries::new(period);
        if [9, 10, 11, 12, 13].contains(&period) {
            let observed = match period {
                11 => 1,
                12 => 2,
                13 => 10,
                _ => period,
            };
            row.observations
                .push(dated_food(&config, 0, observed, period, observed));
        }
        row.observations
            .push(dated_food(&config, 1, period, period, 0));
        journal.append(row).expect("ordered periods");
    }
    let view = babylon_practice_contract::organizer_view(
        &config,
        &state,
        &journal,
        config.controlled_actor_id,
    )
    .expect("acquired history");
    let retained: Vec<_> = view
        .observations
        .iter()
        .filter(|r| r.subject_id == config.aid_bindings[0].partner.actor_id)
        .map(|r| (r.observed_period, r.acquired_period))
        .collect();
    assert_eq!(retained, [(9, 9), (10, 13)]);
}
