//! A command whose preview is clean and that admission accepts resolves: resolution may report that
//! the period lacked the hours, never refuse the period. A refused period cannot be replayed with the
//! same stored command, so such a mismatch stops the campaign.

use super::{agitation, aid, support};
use babylon_practice_contract::{
    DoctrineLines, OrganizerChoice, OrganizerCollectionFact, OrganizerCollectionOutcome,
    OrganizerCommitment, OrganizerConfig, OrganizerContribution, OrganizerDoctrineTerms,
    OrganizerError, OrganizerHearingConfig, OrganizerHearingDelegation, OrganizerHearingMandate,
    OrganizerHearingOffer, OrganizerHouseholdBinding, OrganizerInquiry, OrganizerMaterialSupport,
    OrganizerOutcome, OrganizerParticipant, OrganizerState, OrganizerStrikeTerms,
    OrganizerTimeBindingMode, TreeKind, TreeNodeId,
};
use std::collections::BTreeSet;
use std::mem;

const BODY: u64 = 201;
const CLAIMANT_CONTRIBUTOR: u64 = 206;

/// The agitating campaign with a strike site, the doctrine tree and the county hearing in
/// `hearing_period`. The organizer body promises `promise` hours to the organization's practice
/// beside its 16 standing hours, as the national campaign's body promises its contact hours.
fn campaign(promise: u64, hearing_period: u64) -> OrganizerConfig {
    let mut config = agitation::agitating();
    config.strike = Some(OrganizerStrikeTerms {
        site_id: [21; 32],
        unit_id: [22; 32],
    });
    config.doctrine = Some(OrganizerDoctrineTerms {
        lines: DoctrineLines::Whole,
    });
    config.participants.push(OrganizerParticipant {
        contributor_id: CLAIMANT_CONTRIBUTOR,
        label: "Claimant delegate".into(),
        available_hours: 2,
        commitments: vec![OrganizerContribution {
            actor_id: 107,
            hours: 2,
        }],
        concern: String::new(),
        objection: String::new(),
        review_condition: String::new(),
    });
    let OrganizerTimeBindingMode::Household { bindings } = &mut config.time_binding else {
        panic!("the captured fixture binds real household time");
    };
    bindings.push(OrganizerHouseholdBinding {
        contributor_id: CLAIMANT_CONTRIBUTOR,
        principal_id: [206; 32],
    });
    config.hearing = Some(OrganizerHearingConfig {
        county_geoid: "26163".into(),
        period: hearing_period,
        review_period: hearing_period + 1,
        claimant_actor_id: 107,
        claimant_authority_id: [57; 16],
        claimant_label: "Claimants' assembly".into(),
        claimant_claim: "A dated answer on relief eligibility".into(),
        partner_claim: "A public register of relief referrals".into(),
        claimant_delegation: OrganizerHearingDelegation {
            delegate_label: "Assembly secretary".into(),
            authorizing_households: 2,
        },
        partner_delegation: OrganizerHearingDelegation {
            delegate_label: "Aid case delegate".into(),
            authorizing_households: 4,
        },
        attendance_hours: 2,
        claimant_mandate: OrganizerHearingMandate::EitherProceduralOffer,
        partner_mandate: OrganizerHearingMandate::Settle(OrganizerHearingOffer::JointMinutes),
    });
    let body = config
        .participants
        .iter_mut()
        .find(|row| row.contributor_id == BODY)
        .expect("the organizer body");
    body.commitments[0].hours = promise;
    if promise < config.contact_hours {
        // Each practice fits the promise, so the base loop stays open to the short-promise body.
        config.contact_hours = promise;
        config.inquiry_hours = promise;
        config
            .agitation
            .as_mut()
            .expect("the agitation terms")
            .agitation_hours = promise;
    }
    babylon_practice_contract::validate_organizer_config(&config).expect("the campaign is valid");
    config
}

/// The body as the national campaign opens it: 8 standing hours, 2 promised to the organization's practice and 2 to
/// the workplace committee's, which has no hours but these. A contact takes 4 of the 8.
fn one_body_for_both(hearing_period: u64) -> OrganizerConfig {
    let mut config = campaign(2, hearing_period);
    let committee = config.workplace_partner.actor_id;
    for row in &mut config.participants {
        row.commitments
            .retain(|promise| promise.actor_id != committee);
        if row.contributor_id == BODY {
            row.available_hours = 8;
            row.commitments.push(OrganizerContribution {
                actor_id: committee,
                hours: 2,
            });
            row.commitments.sort_by_key(|promise| promise.actor_id);
        }
    }
    config
        .participants
        .retain(|row| !row.commitments.is_empty());
    let kept: BTreeSet<u64> = config
        .participants
        .iter()
        .map(|row| row.contributor_id)
        .collect();
    let OrganizerTimeBindingMode::Household { bindings } = &mut config.time_binding else {
        panic!("the captured fixture binds real household time");
    };
    bindings.retain(|row| kept.contains(&row.contributor_id));
    config.partner_response_hours = 2;
    babylon_practice_contract::validate_organizer_config(&config).expect("the campaign is valid");
    config
}

fn declare(slug: &str) -> OrganizerChoice {
    OrganizerChoice::DeclareDoctrine {
        node: TreeNodeId::new(slug)
            .expect("an authored slug")
            .identity(TreeKind::Doctrine),
    }
}

/// Every choice the campaign can be asked for, each doctrine node declared included.
fn choices() -> Vec<OrganizerChoice> {
    let site = agitation::terms().workplace_cell;
    let mut out = vec![
        OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
        OrganizerChoice::Inquiry(OrganizerInquiry::MaintenanceReceived),
        OrganizerChoice::Reinforce,
        OrganizerChoice::Collect,
        OrganizerChoice::Hold,
        OrganizerChoice::PauseStanding,
        OrganizerChoice::ResumeStanding,
        OrganizerChoice::InviteToHearing(OrganizerHearingOffer::ClaimantOnly),
        OrganizerChoice::InviteToHearing(OrganizerHearingOffer::JointMinutes),
        OrganizerChoice::CallStrike {
            asked_steps: 1,
            workplace: None,
        },
        OrganizerChoice::WithdrawStrike,
        OrganizerChoice::Agitate { site },
    ];
    out.extend(
        babylon_practice_contract::doctrine_tree_catalog()
            .nodes()
            .map(|node| OrganizerChoice::DeclareDoctrine {
                node: node.identity(),
            }),
    );
    out
}

/// The material close's report of a collection that collected its whole target in two hours.
fn collected(commitment: &OrganizerCommitment, period: u64) -> OrganizerCollectionFact {
    let mut bytes = b"babylon.collection-household-contribution.v1\0".to_vec();
    bytes.extend_from_slice(&commitment.commitment_id);
    bytes.extend_from_slice(&[93; 32]);
    for value in [period, 101, BODY] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    bytes.extend_from_slice(&[201; 32]);
    bytes.extend_from_slice(&babylon_practice_contract::organizer_time_unit_id().as_bytes());
    OrganizerCollectionFact {
        period,
        admitted_period: period - 1,
        original_commitment_id: commitment.commitment_id,
        command_nonce: commitment.command.nonce,
        mandate_id: [93; 32],
        source_hash: [94; 32],
        actor_id: 101,
        contributor_id: BODY,
        household_principal_id: [201; 32],
        organization_account_id: [96; 32],
        labor_unit_id: babylon_practice_contract::organizer_time_unit_id().as_bytes(),
        requested_cash_micros: 2,
        collected_cash_micros: 2,
        performed_hours: 2,
        outcome: OrganizerCollectionOutcome::Collected,
        transfer_ordinal: Some(0),
        contribution_use_id: babylon_kernel::content_digest::sha256_of(&bytes),
    }
}

/// Resolve the next period with `choice` where its preview is clean and admission accepts it, the
/// body's household having `hours`; `None` where the preview or admission refuses the choice.
fn resolve(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
    hours: u64,
) -> Option<Result<OrganizerState, OrganizerError>> {
    let command = support::command(config, state, choice);
    let preview = babylon_practice_contract::preview_organizer(config, state, &command)
        .expect("the choice previews");
    if preview.refusal.is_some() {
        return None;
    }
    let commitment = babylon_practice_contract::admit_organizer(config, state, &command).ok()?;
    let period = state.period + 1;
    let mut time = aid::time(config, BODY, hours);
    time.period = period;
    let fact = (choice == OrganizerChoice::Collect).then(|| collected(&commitment, period));
    Some(
        babylon_practice_contract::resolve_organizer_period_with_time(
            config,
            state,
            &support::facts(period, 160),
            Some(&commitment),
            &time,
            OrganizerMaterialSupport {
                aid: &[],
                collection: fact.as_ref(),
                funds_micros: 0,
            },
        )
        .map(|resolved| resolved.state),
    )
}

#[test]
fn every_admitted_choice_resolves_in_the_hearings_period_its_review_and_after() {
    let site = agitation::terms().workplace_cell;
    // The acts that walk the campaign on, period by period, so the strike can be called and
    // withdrawn and the standing work paused and resumed.
    let walk = [
        OrganizerChoice::Agitate { site },
        OrganizerChoice::Agitate { site },
        OrganizerChoice::Agitate { site },
        OrganizerChoice::CallStrike {
            asked_steps: 1,
            workplace: None,
        },
        OrganizerChoice::PauseStanding,
        OrganizerChoice::ResumeStanding,
        OrganizerChoice::WithdrawStrike,
        OrganizerChoice::Hold,
    ];
    let lines: [&[&str]; 5] = [
        &[],
        &["social-investigation", "from-the-masses-to-the-masses"],
        &[
            "social-investigation",
            "from-the-masses-to-the-masses",
            "workplace-committees",
        ],
        &["workplace-committees"],
        &["binding-meetings", "criticism-and-self-criticism"],
    ];
    let mut refused = vec![];
    let mut resolved = BTreeSet::new();
    for promise in [2, 16] {
        for hours in [16, 6, 2] {
            for line in lines {
                // The line is declared first, one node a period; the hearing meets right after.
                let config = campaign(promise, u64::try_from(line.len()).expect("few") + 1);
                let mut state = babylon_practice_contract::initial_organizer_state(&config)
                    .expect("the campaign opens");
                for slug in line {
                    state = resolve(&config, &state, declare(slug), 16)
                        .expect("the line's node is admitted")
                        .expect("the line's node resolves");
                }
                for next in walk {
                    for choice in choices() {
                        match resolve(&config, &state, choice, hours) {
                            Some(Err(error)) => {
                                refused.push((promise, hours, state.period + 1, choice, error));
                            }
                            Some(Ok(_)) => {
                                resolved.insert(format!("{:?}", mem::discriminant(&choice)));
                            }
                            None => {}
                        }
                    }
                    state = [next, OrganizerChoice::Hold, OrganizerChoice::PauseStanding]
                        .into_iter()
                        .find_map(|choice| resolve(&config, &state, choice, 16))
                        .expect("an act walks the campaign on")
                        .expect("the walking act resolves");
                }
            }
        }
    }
    assert_eq!(refused, vec![], "admitted, then refused at resolution");
    assert_eq!(
        resolved.len(),
        11,
        "every choice but the aid gifts and the review contact, which need their own supports, \
         resolved at least once"
    );
}

/// Two lines whose upkeep is paid from the body's 8 hours: the first leaves a contact its 4, the second doesn't.
const LONG_LINES: [&[&str]; 2] = [
    &[
        "social-investigation",
        "from-the-masses-to-the-masses",
        "workplace-committees",
        "wage-demands",
    ],
    &[
        "social-investigation",
        "from-the-masses-to-the-masses",
        "workplace-committees",
        "wage-demands",
        "thirty-for-forty",
    ],
];

/// The campaign of one body with `line` held, however many turns its study takes.
fn holding(line: &[&str]) -> (OrganizerConfig, OrganizerState) {
    let config = one_body_for_both(60);
    let mut state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    for slug in line {
        for _ in 0..12 {
            match resolve(&config, &state, declare(slug), 16) {
                Some(next) => state = next.expect("the line's node resolves"),
                None => break,
            }
        }
    }
    let book = state
        .doctrine
        .as_ref()
        .expect("the campaign plays the tree");
    assert_eq!(book.adoptions().len(), line.len(), "the whole line is held");
    (config, state)
}

#[test]
fn an_act_the_body_has_no_hours_left_for_is_not_offered() {
    for line in LONG_LINES {
        let (config, state) = holding(line);
        for choice in choices() {
            if let Some(Err(error)) = resolve(&config, &state, choice, 16) {
                panic!(
                    "{choice:?} was offered with {line:?} held, then refused the turn: {error:?}"
                );
            }
        }
    }
}

#[test]
fn an_accepted_act_whose_hours_went_to_upkeep_is_short_of_time_and_the_turn_goes_on() {
    let (config, state) = holding(LONG_LINES[1]);
    // An earlier build accepted this order without looking at the upkeep.
    let mut before = state.clone();
    before.doctrine = babylon_practice_contract::initial_organizer_state(&config)
        .expect("the campaign opens")
        .doctrine;
    let command = support::command(&config, &state, OrganizerChoice::Reinforce);
    let accepted = babylon_practice_contract::admit_organizer(&config, &before, &command)
        .expect("accepted with no upkeep to pay");
    assert_eq!(
        babylon_practice_contract::admit_accepted(&config, &state, &command),
        Ok(accepted.clone()),
        "the saved order is read back as it was accepted"
    );
    let period = state.period + 1;
    let mut time = aid::time(&config, BODY, 16);
    time.period = period;
    let resolved = babylon_practice_contract::resolve_organizer_period_with_time(
        &config,
        &state,
        &support::facts(period, 160),
        Some(&accepted),
        &time,
        OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the turn goes on");
    let receipt = &resolved.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::InsufficientTime);
    assert!(receipt.time_use.is_empty(), "an act not made takes no hour");
}
