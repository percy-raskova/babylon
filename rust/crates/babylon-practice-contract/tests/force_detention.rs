//! ADR347's verification fixtures for detention by three forces (C.4 to C.8): the exact length
//! draw, the order in which the forces take members, each force's choice to watch, detain or
//! hold, and the record and events that keep them.

use babylon_kernel::replay::{ReplaySeed, ReplaySessionId, RngDomain};
use babylon_kernel::rng::KernelRng;
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CityPdCase, CityPdCaseSource, CityPdCaseStatus, CityPdDecision, CityPdDecisionReceipt,
    CityPdDetentionIntent, CityPdDetentionRecord, Detention, DetentionAgendaItem, DetentionAnswer,
    DetentionDecision, DetentionDraw, DetentionError, DetentionHold, DetentionPayment,
    DetentionRecordError, DetentionTerms, DetentionWatch, DocumentableLead, DocumentedLead,
    DocumentedParticipant, DocumentedRecord, EventActor, EventCost, ForceDetentionChoice,
    ForceDetentionDecision, ForceKind, ForceWeighing, HeldDetention, LiberalActKind,
    OrganizationMemberId, ParticipantStanding, PendingDetention, RankedParticipant,
    CITY_PD_DETENTION_SCHEMA_VERSION, DETENTION_LENGTH_DOMAIN, DETENTION_WATCH_PERIODS,
    DETENTION_WEIGHING_ORDER, FEDERAL_DETENTION_LONGEST_PERIODS, PUBLIC_ACT_MEMORY_PERIODS,
};
use std::collections::BTreeSet;

const ORGANIZATION: u64 = 41;
const PRICE: EventCost = cost(8, 192_000_000);
const PLENTY: EventCost = cost(1_000, 24_000_000_000);

const fn cost(hours: u64, money_micros: i128) -> EventCost {
    EventCost {
        hours,
        money_micros,
    }
}

const fn member(tail: u8) -> [u8; 32] {
    let mut identity = [0; 32];
    identity[31] = tail;
    identity
}

fn open_case() -> CityPdCase {
    CityPdCase {
        case_id: [1; 32],
        actor_id: 7,
        subject_id: ORGANIZATION,
        county: *b"26163",
        public_venue_id: [1; 32],
        source_id: [2; 32],
        source_kind: CityPdCaseSource::CapturedPublicRecord,
        source_receipt_id: None,
        case_source_witness_id: None,
        observed_period: 0,
        acquired_period: 0,
        status: CityPdCaseStatus::Open,
    }
}

/// A documented member with `ties` documented ties and `recent` new records in the window, who acted in public
/// once in it and led City PD to nobody new.
const fn participant(tail: u8, ties: u64, recent: u64) -> DocumentedParticipant {
    DocumentedParticipant {
        participant_id: member(tail),
        organization_id: ORGANIZATION,
        standing: ParticipantStanding::Member,
        contacts: ties,
        commitments: 0,
        public_activities: 0,
        recent_records: recent,
        new_ties: 0,
        new_acts: 1,
    }
}

/// Four members, best-documented first: 2, 3, 4, 5, none of them yielding.
fn quiet_file() -> Vec<DocumentedParticipant> {
    vec![
        participant(5, 1, 0),
        participant(4, 2, 0),
        participant(3, 3, 0),
        participant(2, 4, 0),
    ]
}

const fn weighing(kind: ForceKind, available: EventCost) -> ForceWeighing {
    ForceWeighing {
        kind,
        available,
        price: PRICE,
    }
}

/// All three forces, able to pay, listed lowest tier first to show the order is the rule's.
fn three_forces() -> Vec<ForceWeighing> {
    vec![
        weighing(ForceKind::CityPd, PLENTY),
        weighing(ForceKind::StatePolice, PLENTY),
        weighing(ForceKind::Federal, PLENTY),
    ]
}

fn decide(file: &[DocumentedParticipant], forces: &[ForceWeighing]) -> Vec<ForceDetentionDecision> {
    practice_contract::decide_force_detentions(&[open_case()], file, forces)
        .expect("the file is well formed")
}

/// Each force with whom it took and how: `Some((member tail, detains))`, or None when it held.
fn taken(decisions: &[ForceDetentionDecision]) -> Vec<(ForceKind, Option<(u8, bool)>)> {
    decisions
        .iter()
        .map(|decided| {
            let detains = matches!(decided.decision, DetentionDecision::Detain { .. });
            (decided.kind, decided.taken().map(|id| (id[31], detains)))
        })
        .collect()
}

// --- The exact length draw (C.6) ---

/// The draw City PD took before the other forces: refuse `u64::MAX`, then `drawn mod 3 + 1`.
fn city_pd_draw_as_it_was(
    session: &ReplaySessionId,
    seed: ReplaySeed,
    period: u64,
    participant: [u8; 32],
) -> DetentionDraw {
    let domain = RngDomain::try_from(DETENTION_LENGTH_DOMAIN).expect("the domain");
    let mut rng = KernelRng::for_carrier(session, seed, period, &domain, &participant)
        .expect("the identity keys a stream");
    loop {
        let drawn = rng.next_u64();
        if drawn != u64::MAX {
            return DetentionDraw {
                periods: drawn % 3 + 1,
                drawn,
            };
        }
    }
}

#[test]
fn three_lengths_refuse_only_the_largest_value_as_city_pds_draw_always_did() {
    for drawn in [0, 1, 2, 3, u64::MAX - 3, u64::MAX - 2, u64::MAX - 1] {
        assert_eq!(
            practice_contract::exact_length(3, drawn),
            Some(drawn % 3 + 1),
            "{drawn} is accepted"
        );
    }
    assert_eq!(practice_contract::exact_length(3, u64::MAX), None);
    let session = ReplaySessionId::try_from("adjusted/national-tick").expect("a session");
    for seed in [0, 319, -7, i64::MAX] {
        for period in [1, 16, 52] {
            for tail in 0..40 {
                let seed = ReplaySeed::new(seed);
                let old = city_pd_draw_as_it_was(&session, seed, period, member(tail));
                assert_eq!(
                    practice_contract::draw_detention_length(&session, seed, period, member(tail)),
                    Ok(old)
                );
                assert_eq!(
                    practice_contract::draw_force_detention_length(
                        ForceKind::CityPd,
                        &session,
                        seed,
                        period,
                        member(tail)
                    ),
                    Ok(old),
                    "City PD's draw keeps its bytes on fixed seeds"
                );
            }
        }
    }
}

#[test]
fn twelve_lengths_refuse_exactly_the_four_largest_values() {
    for refused in 0..4 {
        assert_eq!(
            practice_contract::exact_length(12, u64::MAX - refused),
            None,
            "u64::MAX - {refused} is refused"
        );
    }
    let largest = u64::MAX - 4;
    assert_eq!(
        practice_contract::exact_length(12, largest),
        Some(12),
        "the largest value accepted completes a whole round of twelve lengths"
    );
    assert_eq!(practice_contract::exact_length(12, 0), Some(1));
    assert_eq!(practice_contract::exact_length(12, 11), Some(12));
    // The values accepted, 0 to 2^64 - 5, are a whole multiple of twelve: each length takes
    // exactly (2^64 - 4) / 12 of them.
    let accepted = (1_u128 << 64) - 4;
    assert_eq!(accepted % 12, 0);
    assert_eq!(practice_contract::exact_length(0, 5), None);
}

#[test]
fn a_federal_length_is_one_to_twelve_periods_from_its_own_stream_and_replays() {
    let session = ReplaySessionId::try_from("adjusted/national-tick").expect("a session");
    let draws = |kind| -> Vec<DetentionDraw> {
        (0..120)
            .map(|tail| {
                practice_contract::draw_force_detention_length(
                    kind,
                    &session,
                    ReplaySeed::new(319),
                    9,
                    member(tail),
                )
                .expect("the identity keys a stream")
            })
            .collect()
    };
    let federal = draws(ForceKind::Federal);
    assert_eq!(
        federal,
        draws(ForceKind::Federal),
        "a replay draws the same"
    );
    for periods in 1..=FEDERAL_DETENTION_LONGEST_PERIODS {
        assert!(
            federal.iter().any(|draw| draw.periods == periods),
            "{periods} is drawn among 120 detentions"
        );
    }
    for draw in &federal {
        assert_eq!(
            practice_contract::exact_length(FEDERAL_DETENTION_LONGEST_PERIODS, draw.drawn),
            Some(draw.periods)
        );
    }
    let state = draws(ForceKind::StatePolice);
    assert!(state.iter().all(|draw| (1..=3).contains(&draw.periods)));
    assert_ne!(
        state.iter().map(|draw| draw.drawn).collect::<Vec<_>>(),
        draws(ForceKind::CityPd)
            .iter()
            .map(|draw| draw.drawn)
            .collect::<Vec<_>>(),
        "the state force draws from its own stream, not City PD's"
    );
    let odds = practice_contract::force_detention_length_odds(ForceKind::Federal, federal[0]);
    assert_eq!(odds.outcomes.len(), 12);
    assert!(odds
        .outcomes
        .iter()
        .all(|row| (row.numerator, row.denominator) == (1, 12)));
    assert_eq!(odds.drawn, federal[0].periods);
}

// --- Who weighs whom (C.4, Q4) ---

#[test]
fn the_forces_weigh_highest_tier_first_and_each_takes_the_next_free_member() {
    assert_eq!(
        DETENTION_WEIGHING_ORDER,
        [
            ForceKind::Federal,
            ForceKind::StatePolice,
            ForceKind::CityPd
        ]
    );
    let decisions = decide(&quiet_file(), &three_forces());
    assert_eq!(
        taken(&decisions),
        [
            (ForceKind::Federal, Some((2, true))),
            (ForceKind::StatePolice, Some((3, true))),
            (ForceKind::CityPd, Some((4, true))),
        ],
        "a quiet organization loses its three best-documented members in one close"
    );
    // Each force's ranking is the members no force before it took.
    let rankings: Vec<Vec<u8>> = decisions
        .iter()
        .map(|decided| {
            decided
                .decision
                .ranking()
                .iter()
                .map(|row| row.participant_id[31])
                .collect()
        })
        .collect();
    assert_eq!(rankings, [vec![2, 3, 4, 5], vec![3, 4, 5], vec![4, 5]]);
}

#[test]
fn a_force_whose_tag_is_not_held_does_not_weigh_and_city_pd_alone_weighs_as_it_did() {
    let alone = decide(&quiet_file(), &[weighing(ForceKind::CityPd, PLENTY)]);
    let [only] = alone.as_slice() else {
        panic!("City PD alone decides");
    };
    assert_eq!(
        only.decision,
        practice_contract::decide_detention(&[open_case()], &quiet_file(), PLENTY, PRICE)
            .expect("a decision"),
        "before the fusion center City PD weighs the best-documented member, as it did"
    );
    let state_and_pd = decide(
        &quiet_file(),
        &[
            weighing(ForceKind::StatePolice, PLENTY),
            weighing(ForceKind::CityPd, PLENTY),
        ],
    );
    assert_eq!(
        taken(&state_and_pd),
        [
            (ForceKind::StatePolice, Some((2, true))),
            (ForceKind::CityPd, Some((3, true))),
        ],
        "after the fusion center two members are at risk at each close"
    );
}

#[test]
fn with_too_few_members_the_last_forces_find_no_one() {
    let decisions = decide(&quiet_file()[2..], &three_forces());
    assert_eq!(
        taken(&decisions),
        [
            (ForceKind::Federal, Some((2, true))),
            (ForceKind::StatePolice, Some((3, true))),
            (ForceKind::CityPd, None),
        ]
    );
    assert!(matches!(
        decisions[2].decision,
        DetentionDecision::Hold {
            reason: DetentionHold::NoOneDocumented,
            ..
        }
    ));
}

#[test]
fn a_force_that_cannot_pay_takes_no_one_and_the_next_force_weighs_its_candidate() {
    let decisions = decide(
        &quiet_file(),
        &[
            weighing(ForceKind::Federal, PLENTY),
            weighing(ForceKind::StatePolice, cost(7, 24_000_000_000)),
            weighing(ForceKind::CityPd, PLENTY),
        ],
    );
    assert_eq!(
        taken(&decisions),
        [
            (ForceKind::Federal, Some((2, true))),
            (ForceKind::StatePolice, None),
            (ForceKind::CityPd, Some((3, true))),
        ]
    );
    assert!(matches!(
        decisions[1].decision,
        DetentionDecision::Hold {
            reason: DetentionHold::CannotPay,
            ..
        }
    ));
    let poor = decide(
        &quiet_file(),
        &[
            weighing(ForceKind::Federal, cost(1_000, 1)),
            weighing(ForceKind::CityPd, PLENTY),
        ],
    );
    assert_eq!(
        taken(&poor),
        [
            (ForceKind::Federal, None),
            (ForceKind::CityPd, Some((2, true)))
        ],
        "paid hours without the money do not pay either"
    );
}

// --- Watch, detain or hold (C.4, C.5, Q1) ---

#[test]
fn the_federal_force_watches_while_any_member_yields_and_its_watch_shields_its_candidate() {
    // Only member 5, the least documented, still shows up in new records.
    let mut file = quiet_file();
    file[0].recent_records = 1;
    let decisions = decide(&file, &three_forces());
    assert_eq!(
        taken(&decisions),
        [
            (ForceKind::Federal, Some((2, false))),
            (ForceKind::StatePolice, Some((3, true))),
            (ForceKind::CityPd, Some((4, true))),
        ],
        "the federal force watches the leader; the others detain the next two"
    );
    assert!(matches!(
        decisions[0].decision,
        DetentionDecision::Hold {
            reason: DetentionHold::Watching,
            ..
        }
    ));
    // The state force watches only while its own candidate yields. City PD weighs acts against new ties, so
    // two records on member 4, which led to two people, leave it watching while member 5 did nothing.
    file[0].recent_records = 0;
    file[0].new_acts = 0;
    file[1].recent_records = 2;
    file[1].new_ties = 2;
    assert_eq!(
        taken(&decide(&file, &three_forces())),
        [
            (ForceKind::Federal, Some((2, false))),
            (ForceKind::StatePolice, Some((3, true))),
            (ForceKind::CityPd, Some((4, false))),
        ]
    );
    // A yielding leader is watched by the federal force and never reaches the others.
    let mut leader = quiet_file();
    leader[3].recent_records = 1;
    assert_eq!(
        taken(&decide(&leader, &three_forces())),
        [
            (ForceKind::Federal, Some((2, false))),
            (ForceKind::StatePolice, Some((3, true))),
            (ForceKind::CityPd, Some((4, true))),
        ]
    );
    assert!(ForceKind::Federal.watches_the_organization());
    assert!(!ForceKind::StatePolice.watches_the_organization());
    assert!(!ForceKind::CityPd.watches_the_organization());
}

#[test]
fn three_quiet_periods_bring_the_federal_and_state_forces_and_not_city_pd() {
    // A captured record names member 5 in period 4; the window counts it in periods 4 to 6.
    let records = vec![DocumentedRecord {
        member: OrganizationMemberId::from_bytes(member(5)),
        record: [7; 32],
        organization_id: ORGANIZATION,
        acquired_period: 4,
    }];
    let leads: Vec<DocumentedLead> = [(2, 1), (2, 2), (2, 3), (3, 4), (3, 5), (4, 6)]
        .into_iter()
        .map(|(tail, evidence)| DocumentedLead {
            lead: DocumentableLead {
                member: OrganizationMemberId::from_bytes(member(tail)),
                kind: LiberalActKind::LooseTalk,
                evidence: [evidence; 32],
            },
            organization_id: ORGANIZATION,
            acquired_period: 1,
        })
        .collect();
    let at = |period| {
        let file = practice_contract::documented_participants(&leads, &records, None, None, period)
            .expect("a file");
        taken(&decide(&file, &three_forces()))
    };
    let last_yield = 4 + DETENTION_WATCH_PERIODS - 1;
    for period in 4..=last_yield {
        assert_eq!(
            at(period)[0],
            (ForceKind::Federal, Some((2, false))),
            "the federal force watches in period {period}"
        );
    }
    assert_eq!(
        at(last_yield + 1),
        [
            (ForceKind::Federal, Some((2, true))),
            (ForceKind::StatePolice, Some((3, true))),
            (ForceKind::CityPd, Some((4, false))),
        ],
        "two members in one close, while City PD watches those who did nothing in public"
    );
}

// --- No support for a federal detainee (C.7, Q3) ---

fn agenda(force: Option<ForceKind>) -> DetentionAgendaItem {
    DetentionAgendaItem {
        detention: Detention {
            participant_id: member(2),
            organization_id: ORGANIZATION,
            from_period: 5,
            periods: 4,
            supported_at: None,
            force,
        },
        meeting_period: 6,
        support_micros: 40_000_000,
    }
}

#[test]
fn a_federal_detention_refuses_support_and_a_state_detention_allows_it() {
    let federal = agenda(Some(ForceKind::Federal));
    assert_eq!(
        federal.answer(DetentionAnswer::PaySupport),
        Err(DetentionError::SupportRefused)
    );
    assert_eq!(
        federal.answer(DetentionAnswer::Absorb),
        Ok((federal.detention, EventCost::default()))
    );
    let (supported, paid) = agenda(Some(ForceKind::StatePolice))
        .answer(DetentionAnswer::PaySupport)
        .expect("the state force allows support");
    assert_eq!(supported.supported_at, Some(6));
    assert_eq!(paid.money_micros, 40_000_000);
    assert!(agenda(None).answer(DetentionAnswer::PaySupport).is_ok());
}

// --- The record and the events (C.8, E.1) ---

#[test]
fn a_detentions_force_is_absent_for_city_pd_and_named_for_the_others() {
    let city_pd = serde_json::to_string(&agenda(None).detention).expect("JSON");
    assert!(
        !city_pd.contains("force"),
        "City PD's detention keeps its bytes"
    );
    let federal = agenda(Some(ForceKind::Federal)).detention;
    let json = serde_json::to_string(&federal).expect("JSON");
    assert!(json.ends_with(r#""force":"federal"}"#), "{json}");
    assert_eq!(serde_json::from_str::<Detention>(&json).ok(), Some(federal));
    assert_eq!(federal.force_kind(), ForceKind::Federal);
    assert_eq!(agenda(None).detention.force_kind(), ForceKind::CityPd);
}

#[test]
fn each_forces_digest_differs_and_city_pds_keeps_its_own() {
    let decision =
        practice_contract::decide_detention(&[open_case()], &quiet_file(), PLENTY, PRICE)
            .expect("a decision");
    let city_pd = practice_contract::detention_decision_digest(&decision, PLENTY, PRICE);
    let digests: Vec<_> = [
        ForceKind::CityPd,
        ForceKind::StatePolice,
        ForceKind::Federal,
    ]
    .map(|kind| practice_contract::force_detention_decision_digest(kind, &decision, PLENTY, PRICE))
    .to_vec();
    assert_eq!(digests[0], city_pd);
    assert_ne!(digests[1], digests[0]);
    assert_ne!(digests[2], digests[1]);
}

fn ranked(tails: &[(u8, u64, u64)]) -> Vec<RankedParticipant> {
    tails
        .iter()
        .map(|&(tail, ties, recent)| RankedParticipant {
            participant_id: member(tail),
            organization_id: ORGANIZATION,
            documented_ties: ties,
            recent_records: recent,
            new_ties: 0,
            new_acts: 1,
            former_member: false,
        })
        .collect()
}

/// `kind`'s decision of period 4 to detain the first of `ranking`.
fn pending(kind: ForceKind, actor_id: u64, ranking: Vec<RankedParticipant>) -> PendingDetention {
    let decision = DetentionDecision::Detain {
        target: ranking[0],
        ranking: ranking.clone(),
    };
    let ranking_digest =
        practice_contract::force_detention_decision_digest(kind, &decision, PLENTY, PRICE);
    let mut intent = CityPdDetentionIntent {
        intent_id: [0; 32],
        schema_version: CITY_PD_DETENTION_SCHEMA_VERSION,
        campaign_id: [1; 16],
        actor_id,
        authority_id: [2; 16],
        config_digest: [3; 32],
        target_member_id: ranking[0].participant_id,
        organization_id: ORGANIZATION,
        ranking_digest,
        source_period: 4,
        resolve_period: 5,
        price_hours: PRICE.hours,
        price_micros: PRICE.money_micros,
    };
    intent.intent_id =
        practice_contract::city_pd_detention_intent_id(&intent).expect("the intent has an id");
    let mut receipt = CityPdDecisionReceipt {
        decision_id: [0; 32],
        campaign_id: [1; 16],
        actor_id,
        period: 4,
        decision_basis_digest: ranking_digest,
        decision: CityPdDecision::Detain(intent),
        roll: None,
    };
    receipt.decision_id =
        practice_contract::city_pd_decision_id(&receipt).expect("the decision has an id");
    PendingDetention {
        decision: receipt,
        ranking,
        available: PLENTY,
    }
}

fn held(tail: u8, force: Option<ForceKind>, drawn: u64) -> HeldDetention {
    let longest = force
        .unwrap_or(ForceKind::CityPd)
        .longest_detention_periods();
    HeldDetention {
        detention: Detention {
            participant_id: member(tail),
            organization_id: ORGANIZATION,
            from_period: 3,
            periods: practice_contract::exact_length(longest, drawn).expect("an accepted draw"),
            supported_at: None,
            force,
        },
        drawn,
        outcome_event: None,
    }
}

/// A record of the close of period 4 after a federal watch, a state detention and City PD's.
fn three_force_record() -> CityPdDetentionRecord {
    let mut record = CityPdDetentionRecord::opening(DetentionTerms {
        price: PRICE,
        support_hourly_micros: 5_000_000,
    });
    record.pending = Some(pending(
        ForceKind::CityPd,
        7,
        ranked(&[(4, 2, 0), (5, 1, 1)]),
    ));
    record.forces = vec![
        ForceDetentionChoice {
            force: ForceKind::StatePolice,
            watch: None,
            pending: Some(pending(
                ForceKind::StatePolice,
                8,
                ranked(&[(3, 3, 0), (4, 2, 0), (5, 1, 1)]),
            )),
        },
        ForceDetentionChoice {
            force: ForceKind::Federal,
            watch: Some(DetentionWatch {
                period: 4,
                ranking: ranked(&[(2, 4, 0), (3, 3, 0), (4, 2, 0), (5, 1, 1)]),
            }),
            pending: None,
        },
    ];
    record.held = vec![
        held(6, Some(ForceKind::Federal), 10),
        held(7, Some(ForceKind::StatePolice), 1),
        held(8, None, 2),
    ];
    record
}

#[test]
fn a_record_with_three_forces_reads_back_and_an_empty_one_keeps_its_bytes() {
    let record = three_force_record();
    let bytes = practice_contract::encode_city_pd_detention_record(&record).expect("valid");
    assert_eq!(
        practice_contract::decode_city_pd_detention_record(&bytes),
        Ok(record)
    );
    let opening = CityPdDetentionRecord::opening(DetentionTerms {
        price: PRICE,
        support_hourly_micros: 5_000_000,
    });
    let bytes = practice_contract::encode_city_pd_detention_record(&opening).expect("valid");
    let text = String::from_utf8(bytes).expect("JSON after the domain");
    assert!(
        !text.contains("forces") && !text.contains("force"),
        "a City PD-only record writes no new field"
    );
}

#[test]
fn a_record_refuses_what_no_force_could_have_decided() {
    let refused = |change: fn(&mut CityPdDetentionRecord)| {
        let mut record = three_force_record();
        change(&mut record);
        practice_contract::validate_city_pd_detention_record(&record)
    };
    assert_eq!(
        refused(|record| record.forces.reverse()),
        Err(DetentionRecordError::Pending),
        "one row a force, in force order"
    );
    assert_eq!(
        refused(
            |record| record.forces[1].watch.as_mut().expect("watch").ranking[3].recent_records = 0
        ),
        Err(DetentionRecordError::Watch),
        "the federal force watches only while some member yields"
    );
    assert_eq!(
        refused(|record| {
            record.forces[1] = ForceDetentionChoice {
                force: ForceKind::Federal,
                watch: None,
                pending: Some(pending(
                    ForceKind::Federal,
                    9,
                    ranked(&[(2, 4, 0), (3, 3, 0), (4, 2, 0), (5, 1, 1)]),
                )),
            };
        }),
        Err(DetentionRecordError::Pending),
        "the federal force detains only once no member yields"
    );
    assert_eq!(
        refused(|record| {
            record.forces[0].pending = Some(pending(
                ForceKind::StatePolice,
                8,
                ranked(&[(4, 2, 0), (5, 1, 1)]),
            ));
        }),
        Err(DetentionRecordError::Pending),
        "two forces never detain one member"
    );
    assert_eq!(
        refused(|record| {
            record.forces[0].pending = Some(pending(
                ForceKind::CityPd,
                8,
                ranked(&[(3, 3, 0), (4, 2, 0), (5, 1, 1)]),
            ));
        }),
        Err(DetentionRecordError::Pending),
        "a force's digest names the force"
    );
    assert_eq!(
        refused(|record| record.forces[0].watch = Some(DetentionWatch {
            period: 4,
            ranking: ranked(&[(3, 3, 1)]),
        })),
        Err(DetentionRecordError::Pending),
        "a force either watches or detains"
    );
    assert_eq!(
        refused(|record| record.held[0].detention.supported_at = Some(4)),
        Err(DetentionRecordError::Held),
        "no support shortens a federal detention"
    );
    assert_eq!(
        refused(|record| record.held[0].drawn = u64::MAX - 1),
        Err(DetentionRecordError::Held),
        "a federal draw among the four refused values"
    );
    assert_eq!(
        refused(|record| record.held[2].detention.force = Some(ForceKind::CityPd)),
        Err(DetentionRecordError::Held),
        "City PD is named by the field's absence"
    );
}

#[test]
fn a_forces_detention_is_an_act_by_that_force_under_its_own_write() {
    let ranking = ranked(&[(3, 3, 0), (4, 2, 0)]);
    let decision = DetentionDecision::Detain {
        target: ranking[0],
        ranking,
    };
    let draw = DetentionDraw {
        periods: 7,
        drawn: 6,
    };
    let detention = Detention::by(ForceKind::Federal, &ranking_target(&decision), 5, draw);
    let events = practice_contract::detention_events(
        &decision,
        &detention,
        draw,
        9,
        [9; 32],
        DetentionPayment {
            available: PLENTY,
            price: PRICE,
        },
        0,
    )
    .expect("the events")
    .expect("a detention");
    assert_eq!(events.act.actor, Some(EventActor::StateApparatus(9)));
    assert_eq!(events.act.cost, PRICE);
    assert_eq!(
        events.act.causes,
        vec![practice_contract::EventCause::Decision(
            practice_contract::detention_event_decision_digest(
                practice_contract::force_detention_decision_digest(
                    ForceKind::Federal,
                    &decision,
                    PLENTY,
                    PRICE
                ),
                5,
            )
        )],
        "the record names the force's decision with the period the detention began"
    );
    let outcome = events.outcome.expect("an outcome");
    let [write] = outcome.writes.as_slice() else {
        panic!("one write");
    };
    assert!(
        write.starts_with("federal-force/detained/") && write.ends_with("/7-periods"),
        "{write}"
    );
}

fn ranking_target(decision: &DetentionDecision) -> RankedParticipant {
    decision.ranking()[0]
}

// --- Former members rank last (the Director's ruling of 2026-12-16); a quiet file pauses
// pursuit but never shrinks (the Director's ruling of 2026-12-17) ---

/// A lead naming member `tail`, filed in `period`.
fn lead_in(tail: u8, evidence: u8, period: u64) -> DocumentedLead {
    DocumentedLead {
        lead: DocumentableLead {
            member: OrganizationMemberId::from_bytes(member(tail)),
            kind: LiberalActKind::LooseTalk,
            evidence: [evidence; 32],
        },
        organization_id: ORGANIZATION,
        acquired_period: period,
    }
}

/// Member 2 named three times in period 1, member 3 once in period 1 and member 4 twice in
/// period 5; member 2 has since left the roster.
fn leads_of_a_departed_member() -> (Vec<DocumentedLead>, BTreeSet<[u8; 32]>) {
    let mut leads = vec![
        lead_in(2, 1, 1),
        lead_in(2, 2, 1),
        lead_in(2, 3, 1),
        lead_in(3, 4, 1),
        lead_in(4, 5, 5),
        lead_in(4, 6, 5),
    ];
    leads.sort_by_key(|row| row.lead);
    (leads, BTreeSet::from([member(3), member(4)]))
}

#[test]
fn current_members_rank_first_and_a_former_member_after_them() {
    let (leads, roster) = leads_of_a_departed_member();
    let file = |roster| {
        practice_contract::documented_participants(&leads, &[], None, roster, 5).expect("a file")
    };
    let standings: Vec<_> = file(Some(&roster))
        .iter()
        .map(|row| (row.participant_id[31], row.standing))
        .collect();
    assert_eq!(
        standings,
        [
            (2, ParticipantStanding::FormerMember),
            (3, ParticipantStanding::Member),
            (4, ParticipantStanding::Member),
        ]
    );
    let ranking = practice_contract::rank_detention_targets(&[open_case()], &file(Some(&roster)))
        .expect("a ranking");
    assert_eq!(
        ranking
            .iter()
            .map(|row| (
                row.participant_id[31],
                row.documented_ties,
                row.former_member
            ))
            .collect::<Vec<_>>(),
        [(4, 2, false), (3, 1, false), (2, 3, true)],
        "the best-documented has left, so the current members come first"
    );
    assert_eq!(
        taken(&decide(&file(Some(&roster)), &three_forces())),
        [
            (ForceKind::Federal, Some((4, true))),
            (ForceKind::StatePolice, Some((3, true))),
            (ForceKind::CityPd, Some((2, false))),
        ],
        "each force takes a current member before anyone who left, and City PD watches one who did nothing"
    );
    assert_eq!(
        taken(&decide(&file(None), &three_forces()))[0],
        (ForceKind::Federal, Some((2, true))),
        "with no roster read the file ranks by its ties alone"
    );
}

#[test]
fn a_quiet_stretch_pauses_pursuit_but_the_file_and_its_count_never_shrink() {
    let (leads, roster) = leads_of_a_departed_member();
    let opening = CityPdDetentionRecord::opening(DetentionTerms {
        price: PRICE,
        support_hourly_micros: 0,
    });
    let pursued = |leads: &[DocumentedLead], records: &[DocumentedRecord], period| {
        practice_contract::documented_participants(leads, records, None, Some(&roster), period)
            .expect("a file")
            .iter()
            .map(|row| (row.participant_id[31], row.contacts + row.public_activities))
            .collect::<Vec<_>>()
    };
    let last = 1 + PUBLIC_ACT_MEMORY_PERIODS - 1;
    assert_eq!(
        pursued(&leads, &[], last),
        [(2, 3), (3, 1), (4, 2)],
        "named in period 1, still pursued in {last}"
    );
    assert_eq!(
        pursued(&leads, &[], last + 1),
        [(4, 2)],
        "thirteen periods with no record: pursuit of members 2 and 3 pauses, current or not"
    );
    assert_eq!(
        pursued(&leads, &[], 5 + PUBLIC_ACT_MEMORY_PERIODS),
        Vec::<(u8, u64)>::new()
    );
    // The file and its count never shrink across the quiet stretch.
    let record = CityPdDetentionRecord {
        file: leads.clone(),
        ..opening.clone()
    };
    let mut count = 0;
    for period in 1..=5 + PUBLIC_ACT_MEMORY_PERIODS + 5 {
        let ranked = pursued(&record.file, &record.records, period).len();
        assert!(record.known_members() >= count, "period {period}");
        count = record.known_members();
        assert_eq!(
            count, 3,
            "period {period}: {ranked} pursued, all three on file"
        );
    }
    assert_eq!(record.file, leads, "nothing in the file is deleted");
    // A new lead brings a quiet member back with every tie the file holds on them: member 2, three
    // ties in period 1, named again in period 20, ranks with four, after the current members.
    let mut renamed = leads.clone();
    renamed.push(lead_in(2, 7, 20));
    renamed.sort_by_key(|row| row.lead);
    assert_eq!(pursued(&renamed, &[], 20), [(2, 4)]);
    // So does a captured public record: member 3, quiet since period 1, named by one in period 20.
    let captured = [DocumentedRecord {
        member: OrganizationMemberId::from_bytes(member(3)),
        record: [8; 32],
        organization_id: ORGANIZATION,
        acquired_period: 20,
    }];
    assert_eq!(pursued(&renamed, &captured, 20), [(2, 4), (3, 2)]);
    let file =
        practice_contract::documented_participants(&renamed, &captured, None, Some(&roster), 20)
            .expect("a file");
    let ranking =
        practice_contract::rank_detention_targets(&[open_case()], &file).expect("a ranking");
    assert_eq!(
        ranking
            .iter()
            .map(|row| (
                row.participant_id[31],
                row.documented_ties,
                row.former_member
            ))
            .collect::<Vec<_>>(),
        [(3, 2, false), (2, 4, true)],
        "the current member first, the former member with all four ties after"
    );
    let grown = CityPdDetentionRecord {
        file: renamed,
        records: captured.to_vec(),
        ..opening
    };
    assert_eq!(grown.known_members(), 3);
}

#[test]
fn a_ranking_of_current_members_keeps_its_bytes_and_a_former_member_is_written_and_ranked_last() {
    let current = ranked(&[(2, 4, 0), (3, 3, 0)]);
    let bytes = serde_json::to_string(&current).expect("it serializes");
    assert!(!bytes.contains("former_member"), "{bytes}");
    let mut with_former = ranked(&[(3, 3, 0), (2, 4, 0)]);
    with_former[1].former_member = true;
    let bytes = serde_json::to_string(&with_former).expect("it serializes");
    assert!(bytes.contains("\"former_member\":true"), "{bytes}");
    let digest = |ranking: &[RankedParticipant]| {
        practice_contract::detention_decision_digest(
            &DetentionDecision::Detain {
                target: ranking[0],
                ranking: ranking.to_vec(),
            },
            PLENTY,
            PRICE,
        )
    };
    let mut unmarked = with_former.clone();
    unmarked[1].former_member = false;
    assert_ne!(
        digest(&with_former),
        digest(&unmarked),
        "the digest names who has left"
    );
    // A record whose ranking puts a former member before a current one is refused.
    let mut misordered = ranked(&[(2, 4, 0), (3, 3, 0)]);
    misordered[0].former_member = true;
    let record = CityPdDetentionRecord {
        pending: Some(pending(ForceKind::CityPd, 7, misordered)),
        ..CityPdDetentionRecord::opening(DetentionTerms {
            price: PRICE,
            support_hourly_micros: 0,
        })
    };
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&record),
        Err(DetentionRecordError::Pending)
    );
    let ordered = CityPdDetentionRecord {
        pending: Some(pending(ForceKind::CityPd, 7, with_former)),
        ..record
    };
    assert_eq!(
        practice_contract::validate_city_pd_detention_record(&ordered),
        Ok(())
    );
}
