//! ADR344's verification fixtures for City PD's detention of known organizers.

use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CityPdCase, CityPdCaseSource, CityPdCaseStatus, Detention, DetentionAgendaItem,
    DetentionAnswer, DetentionDecision, DetentionDraw, DetentionError, DetentionHold,
    DetentionPayment, DocumentedParticipant, EventActor, EventCause, EventCost, EventLog,
    EventPractice, ParticipantStanding, COLD_CONTACT_PERIODS, DETENTION_LENGTH_SLOT,
    DETENTION_LONGEST_PERIODS, DETENTION_WATCH_PERIODS,
};

const ORGANIZATION: u64 = 41;
const UNDOCUMENTED: u64 = 42;
const PD: u64 = 7;
const NODE: [u8; 32] = [9; 32];

fn case(subject_id: u64, status: CityPdCaseStatus) -> CityPdCase {
    CityPdCase {
        case_id: [subject_id.to_be_bytes()[7]; 32],
        actor_id: PD,
        subject_id,
        county: *b"26163",
        public_venue_id: [1; 32],
        source_id: [2; 32],
        source_kind: CityPdCaseSource::CapturedPublicRecord,
        source_receipt_id: None,
        case_source_witness_id: None,
        observed_period: 0,
        acquired_period: 0,
        status,
    }
}

/// A 32-byte member identity whose last byte is `tail`; the rest is zero.
const fn member(tail: u8) -> [u8; 32] {
    let mut identity = [0; 32];
    identity[31] = tail;
    identity
}

const fn participant(tail: u8, organization_id: u64, ties: [u64; 3]) -> DocumentedParticipant {
    DocumentedParticipant {
        participant_id: member(tail),
        organization_id,
        standing: ParticipantStanding::Member,
        contacts: ties[0],
        commitments: ties[1],
        public_activities: ties[2],
        recent_records: 0,
    }
}

fn file() -> Vec<DocumentedParticipant> {
    vec![
        participant(3, ORGANIZATION, [1, 1, 1]),
        // The best-documented of all, but in an organization with no case.
        participant(4, UNDOCUMENTED, [9, 9, 9]),
        participant(5, ORGANIZATION, [0, 2, 3]),
        participant(2, ORGANIZATION, [5, 0, 0]),
    ]
}

const fn cost(hours: u64, money_micros: i128) -> EventCost {
    EventCost {
        hours,
        money_micros,
    }
}

const PRICE: EventCost = cost(24, 600_000_000);
/// `member(2)` as the 64 lowercase hex digits an event write names it by.
const MEMBER_2_HEX: &str = "0000000000000000000000000000000000000000000000000000000000000002";

#[test]
fn a_detention_targets_only_documented_participants_and_picks_the_best_documented() {
    let cases = [case(ORGANIZATION, CityPdCaseStatus::Open)];
    let decision =
        practice_contract::decide_detention(&cases, &file(), cost(100, 1_000_000_000), PRICE)
            .expect("the file is well formed");
    let DetentionDecision::Detain { target, ranking } = decision else {
        panic!("a paid PD with a documented organization detains");
    };
    assert_eq!(
        ranking
            .iter()
            .map(|row| (row.participant_id, row.documented_ties))
            .collect::<Vec<_>>(),
        vec![(member(2), 5), (member(5), 5), (member(3), 3)],
        "undocumented organizations are left out; equal ties go to the lower identity"
    );
    assert_eq!(target, ranking[0], "PD takes the best-documented");
}

#[test]
fn a_closed_case_documents_no_one() {
    let cases = [case(ORGANIZATION, CityPdCaseStatus::Closed)];
    let decision =
        practice_contract::decide_detention(&cases, &file(), cost(100, 1_000_000_000), PRICE)
            .expect("well formed");
    assert_eq!(
        decision,
        DetentionDecision::Hold {
            reason: DetentionHold::NoOneDocumented,
            ranking: vec![],
        }
    );
}

#[test]
fn no_funds_or_no_hours_means_no_detention() {
    let cases = [case(ORGANIZATION, CityPdCaseStatus::Open)];
    for available in [cost(23, 1_000_000_000), cost(100, 599_999_999)] {
        let decision = practice_contract::decide_detention(&cases, &file(), available, PRICE)
            .expect("well formed");
        assert!(
            matches!(
                decision,
                DetentionDecision::Hold {
                    reason: DetentionHold::CannotPay,
                    ..
                }
            ),
            "{available:?} cannot pay {PRICE:?}"
        );
        assert_eq!(
            decision.ranking().len(),
            3,
            "god mode still shows the ranking"
        );
    }
}

#[test]
fn a_file_naming_one_participant_twice_is_refused() {
    let mut rows = file();
    rows.push(participant(3, ORGANIZATION, [0, 0, 0]));
    assert_eq!(
        practice_contract::decide_detention(&[], &rows, PRICE, PRICE),
        Err(DetentionError::DuplicateParticipant(member(3)))
    );
}

#[test]
fn the_organizer_is_never_ranked_even_when_best_documented() {
    let cases = [case(ORGANIZATION, CityPdCaseStatus::Open)];
    let organizer = DocumentedParticipant {
        standing: ParticipantStanding::Organizer,
        ..participant(1, ORGANIZATION, [9, 9, 9])
    };
    let mut rows = file();
    rows.push(organizer);
    let decision =
        practice_contract::decide_detention(&cases, &rows, cost(100, 1_000_000_000), PRICE)
            .expect("the file is well formed");
    let DetentionDecision::Detain { target, ranking } = decision else {
        panic!("PD detains a member when the organizer is not open to it");
    };
    assert!(
        ranking
            .iter()
            .all(|row| row.participant_id != organizer.participant_id),
        "the organizer has the most ties and the lowest identity, yet is left out"
    );
    assert_eq!(
        target.participant_id,
        member(2),
        "PD takes the best-documented member instead"
    );

    let alone =
        practice_contract::decide_detention(&cases, &[organizer], cost(100, 1_000_000_000), PRICE)
            .expect("the file is well formed");
    assert_eq!(
        alone,
        DetentionDecision::Hold {
            reason: DetentionHold::NoOneDocumented,
            ranking: vec![],
        },
        "an organization of the organizer alone gives PD no one to detain"
    );
}

#[test]
fn identities_tie_break_as_bytes_and_enter_the_digest_whole() {
    let cases = [case(ORGANIZATION, CityPdCaseStatus::Open)];
    let mut high = [0; 32];
    high[0] = 1;
    let row = |participant_id| DocumentedParticipant {
        participant_id,
        ..participant(0, ORGANIZATION, [1, 1, 1])
    };
    let available = cost(100, 1_000_000_000);
    let decide = |rows: &[DocumentedParticipant]| {
        practice_contract::decide_detention(&cases, rows, available, PRICE)
            .expect("the file is well formed")
    };
    let decision = decide(&[row(high), row(member(255))]);
    assert_eq!(
        decision
            .ranking()
            .iter()
            .map(|ranked| ranked.participant_id)
            .collect::<Vec<_>>(),
        vec![member(255), high],
        "the first byte is the most significant in a tie"
    );
    assert_ne!(
        practice_contract::detention_decision_digest(&decide(&[row(high)]), available, PRICE),
        practice_contract::detention_decision_digest(
            &decide(&[row(member(255))]),
            available,
            PRICE
        ),
        "the digest covers all 32 bytes of the identity"
    );
}

fn detention(periods: u64) -> Detention {
    Detention {
        participant_id: member(2),
        organization_id: ORGANIZATION,
        from_period: 10,
        periods,
        supported_at: None,
        force: None,
    }
}

#[test]
fn a_detained_participant_gives_no_hours_for_the_drawn_length() {
    for periods in 1..=DETENTION_LONGEST_PERIODS {
        let held = detention(periods);
        for period in 8..16 {
            let expected = if (10..10 + periods).contains(&period) {
                0
            } else {
                12
            };
            assert_eq!(
                held.hours_given(period, 12).expect("no overflow"),
                expected,
                "{periods}-period detention at period {period}"
            );
        }
    }
}

#[test]
fn support_shortens_a_detention_by_one_period_but_not_before_the_meeting() {
    let item = |periods, meeting_period| DetentionAgendaItem {
        detention: detention(periods),
        meeting_period,
        support_micros: 250_000_000,
    };
    let (three, paid) = item(3, 11)
        .answer(DetentionAnswer::PaySupport)
        .expect("held at the meeting");
    assert_eq!(three.release_period(), Ok(12), "released one period early");
    assert_eq!(paid, cost(0, 250_000_000));
    let (two, _) = item(2, 11)
        .answer(DetentionAnswer::PaySupport)
        .expect("held at the meeting");
    assert_eq!(
        two.release_period(),
        Ok(11),
        "released at the meeting itself"
    );
    let (absorbed, nothing) = item(3, 11)
        .answer(DetentionAnswer::Absorb)
        .expect("absorbing is always open");
    assert_eq!(absorbed.release_period(), Ok(13));
    assert_eq!(nothing, EventCost::default());
    assert_eq!(
        item(1, 11).answer(DetentionAnswer::PaySupport),
        Err(DetentionError::NotHeldAtMeeting),
        "a participant already free needs no support"
    );
    let twice = DetentionAgendaItem {
        detention: three,
        meeting_period: 11,
        support_micros: 250_000_000,
    };
    assert_eq!(
        twice.answer(DetentionAnswer::PaySupport),
        Err(DetentionError::AlreadySupported)
    );
}

fn lengths(session: &str, seed: i64) -> Vec<u64> {
    let session = ReplaySessionId::try_from(session).expect("a session name");
    (0..60)
        .map(|tail| {
            practice_contract::draw_detention_length(
                &session,
                ReplaySeed::new(seed),
                10,
                member(tail),
            )
            .expect("the identity keys a stream")
            .periods
        })
        .collect()
}

#[test]
fn replay_with_the_same_seed_draws_the_same_lengths() {
    let first = lengths("adjusted/national-tick", 319);
    assert_eq!(first, lengths("adjusted/national-tick", 319));
    assert_ne!(
        first,
        lengths("adjusted/tick-read", 319),
        "another session draws its own"
    );
    for periods in 1..=DETENTION_LONGEST_PERIODS {
        assert!(
            first.contains(&periods),
            "{periods} is drawn among 60 detentions"
        );
    }
    assert!(first
        .iter()
        .all(|periods| (1..=DETENTION_LONGEST_PERIODS).contains(periods)));
}

#[test]
fn a_detention_and_its_support_are_events_with_their_causes() {
    let cases = [case(ORGANIZATION, CityPdCaseStatus::Open)];
    let available = cost(100, 1_000_000_000);
    let decision = practice_contract::decide_detention(&cases, &file(), available, PRICE)
        .expect("well formed");
    let DetentionDecision::Detain { target, .. } = &decision else {
        panic!("PD detains");
    };
    let draw = DetentionDraw {
        periods: 2,
        drawn: 4,
    };
    let held = Detention::new(target, 10, draw);
    let payment = DetentionPayment {
        available,
        price: PRICE,
    };
    let events = practice_contract::detention_events(&decision, &held, draw, PD, NODE, payment, 0)
        .expect("the detention matches its decision")
        .expect("a detention is an act");
    assert_eq!(events.act.actor, Some(EventActor::StateApparatus(PD)));
    assert_eq!(events.act.practice, Some(EventPractice::TreeNode(NODE)));
    assert_eq!(events.act.cost, PRICE);
    let outcome = events.outcome.expect("a detention has an outcome");
    assert_eq!(outcome.draws[0].slot, DETENTION_LENGTH_SLOT);
    assert_eq!(
        outcome.writes,
        vec![format!("city-pd/detained/{MEMBER_2_HEX}/2-periods")],
        "the write names the participant in lowercase hex"
    );

    let mut log = EventLog::new();
    log.append(events.act).expect("the act is valid");
    let outcome_id = log.append(outcome).expect("the outcome follows its act");
    let item = DetentionAgendaItem {
        detention: held,
        meeting_period: 11,
        support_micros: 250_000_000,
    };
    assert_eq!(
        practice_contract::support_event(&item, DetentionAnswer::Absorb, outcome_id, 0),
        None
    );
    let support =
        practice_contract::support_event(&item, DetentionAnswer::PaySupport, outcome_id, 0)
            .expect("paying support is an act");
    assert_eq!(support.actor, Some(EventActor::Organization(ORGANIZATION)));
    assert_eq!(
        support.writes,
        vec![format!("organization/support-paid/{MEMBER_2_HEX}")]
    );
    log.append(support)
        .expect("the support follows the detention in the record");

    let other = Detention::new(
        target,
        10,
        DetentionDraw {
            periods: 3,
            drawn: 5,
        },
    );
    assert!(
        practice_contract::detention_events(&decision, &other, draw, PD, NODE, payment, 0).is_err(),
        "a detention of another length than drawn is refused"
    );
}

/// City PD can detain the same member twice from the same ranking, means and price; the record
/// of events keeps one body for each decision it names, so each act names its decision with the
/// period its detention began.
#[test]
fn a_second_detention_from_the_same_decision_is_named_apart_in_the_record() {
    let cases = [case(ORGANIZATION, CityPdCaseStatus::Open)];
    let available = cost(100, 1_000_000_000);
    let decision = practice_contract::decide_detention(&cases, &file(), available, PRICE)
        .expect("well formed");
    let DetentionDecision::Detain { target, .. } = &decision else {
        panic!("PD detains");
    };
    let draw = DetentionDraw {
        periods: 2,
        drawn: 4,
    };
    let payment = DetentionPayment {
        available,
        price: PRICE,
    };
    let basis = practice_contract::detention_decision_digest(&decision, available, PRICE);
    let cause = |from_period: u64| {
        let held = Detention::new(target, from_period, draw);
        practice_contract::detention_events(&decision, &held, draw, PD, NODE, payment, 0)
            .expect("the detention matches its decision")
            .expect("a detention is an act")
            .act
            .causes
    };
    let first = cause(10);
    assert_eq!(
        first,
        vec![EventCause::Decision(
            practice_contract::detention_event_decision_digest(basis, 10)
        )]
    );
    assert_ne!(
        first,
        vec![EventCause::Decision(basis)],
        "the record's name is not the basis itself"
    );
    assert_ne!(
        cause(14),
        first,
        "a later detention from the same basis is another decision in the record"
    );
}

#[test]
fn city_pd_watches_while_the_best_documented_member_yields_records_and_detains_when_they_stop() {
    assert_eq!(DETENTION_WATCH_PERIODS, 3);
    let cases = [case(ORGANIZATION, CityPdCaseStatus::Open)];
    let available = cost(100, 1_000_000_000);
    let file = |top_yield, second_yield| {
        [
            DocumentedParticipant {
                recent_records: top_yield,
                ..participant(2, ORGANIZATION, [5, 0, 0])
            },
            DocumentedParticipant {
                recent_records: second_yield,
                ..participant(3, ORGANIZATION, [1, 1, 1])
            },
        ]
    };
    let watching = practice_contract::decide_detention(&cases, &file(1, 0), available, PRICE)
        .expect("the file is well formed");
    let DetentionDecision::Hold { reason, ranking } = &watching else {
        panic!("one new record on the best-documented member keeps PD watching");
    };
    assert_eq!(*reason, DetentionHold::Watching);
    assert_eq!(
        ranking
            .iter()
            .map(|row| (row.participant_id, row.recent_records))
            .collect::<Vec<_>>(),
        vec![(member(2), 1), (member(3), 0)],
        "the ranking keeps each member's yield, and PD does not pass to the next member"
    );
    let broke = practice_contract::decide_detention(&cases, &file(1, 0), cost(0, 0), PRICE)
        .expect("the file is well formed");
    assert!(
        matches!(
            broke,
            DetentionDecision::Hold {
                reason: DetentionHold::Watching,
                ..
            }
        ),
        "a force that watches needs no money for it"
    );

    let dried = practice_contract::decide_detention(&cases, &file(0, 4), available, PRICE)
        .expect("the file is well formed");
    let DetentionDecision::Detain { target, ranking } = &dried else {
        panic!("with no new record on the best-documented member PD detains them");
    };
    assert_eq!(target.participant_id, member(2));
    assert_eq!(
        ranking[1].recent_records, 4,
        "only the best-documented member's yield is weighed"
    );
    assert_ne!(
        practice_contract::detention_decision_digest(&dried, available, PRICE),
        practice_contract::detention_decision_digest(
            &practice_contract::decide_detention(&cases, &file(0, 5), available, PRICE)
                .expect("the file is well formed"),
            available,
            PRICE
        ),
        "the decision's digest binds each member's yield"
    );
}

#[test]
fn a_detained_members_contacts_are_cold_for_exactly_three_periods_from_the_start() {
    assert_eq!(COLD_CONTACT_PERIODS, 3);
    for periods in 1..=DETENTION_LONGEST_PERIODS {
        let detention = Detention {
            participant_id: member(2),
            organization_id: ORGANIZATION,
            from_period: 4,
            periods,
            supported_at: None,
            force: None,
        };
        let cold: Vec<u64> = (2..=8)
            .filter(|period| detention.contacts_cold(*period).expect("the periods fit"))
            .collect();
        assert_eq!(
            cold,
            vec![4, 5, 6],
            "the ties are quiet from the first period of the detention, however long it holds"
        );
    }
    let last = Detention {
        participant_id: member(2),
        organization_id: ORGANIZATION,
        from_period: u64::MAX,
        periods: 1,
        supported_at: None,
        force: None,
    };
    assert_eq!(
        last.contacts_cold(u64::MAX),
        Err(DetentionError::Arithmetic)
    );
}
