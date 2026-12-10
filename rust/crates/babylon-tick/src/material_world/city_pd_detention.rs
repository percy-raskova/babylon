//! City PD's detention act in its period (ADR344 R1 and R2, PER-385).
//!
//! The act opens once the State's tree holds the node that sets the
//! `state-detain-known-organizer` tag. At the end of a period City PD decides
//! whether to detain, from the force's paid time the tree's turn left: the
//! best-documented member of its file who is not the organizer and is not
//! already held. The decision resolves in the next period, where the length is
//! drawn. A detention in force stays on the register until the member is free.
//!
//! The file is fed only by the leads the organization's monthly meeting left
//! when it let an act slide. Nothing else documents a member here.
//!
//! The organizer's period runs before City PD's in a tick, so it reads the
//! detentions in force through [`in_force`], which draws the length of the one
//! that begins in the period exactly as City PD's own resolution does.

use babylon_kernel::replay::RngSeedContext;
use babylon_practice_contract::{
    CityPdCase, CityPdCaseStatus, CityPdConfig, CityPdDecision, CityPdDecisionReceipt,
    CityPdDetentionIntent, CityPdDetentionRecord, Detention, DetentionAnswer, DetentionDecision,
    DocumentedLead, HeldDetention, OrganizationMemberId, OrganizerConfig, OrganizerMeetingReceipt,
    OrganizerState, PendingDetention, CITY_PD_DETENTION_SCHEMA_VERSION, DETAIN_KNOWN_ORGANIZER_TAG,
};

use super::state_tree_turn::StateTreeTurn;
use super::{CityPdRegister, CityPdRegisterError};

/// What City PD reads of the organization when it decides a detention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetentionSubject {
    /// The organization's actor identity.
    pub organization_id: u64,
    /// The workplace that City PD's cases on the organization name as their subject.
    pub workplace_id: u64,
    /// The roster identity of the organization's organizer, whom City PD never detains.
    pub organizer_member: [u8; 32],
}

impl DetentionSubject {
    /// The subject of a campaign that keeps an organization book, or None.
    #[must_use]
    pub fn of(config: &OrganizerConfig, state: &OrganizerState) -> Option<Self> {
        let book = state.organization.as_ref()?;
        Some(Self {
            organization_id: config.controlled_actor_id,
            workplace_id: config.workplace_id,
            organizer_member: book.roster.organizer().id.to_bytes(),
        })
    }
}

fn holds(detention: &Detention, period: u64) -> Result<bool, CityPdRegisterError> {
    detention
        .holds(period)
        .map_err(|_| CityPdRegisterError::Limit)
}

/// The detentions in force in `period`, in member order: those the record
/// holds that still hold, and the one decided for `period`, whose length is
/// drawn here from the campaign's seed.
///
/// # Errors
///
/// Returns [`CityPdRegisterError::Decision`] when the record's decision is not
/// a detention of `period` or its draw cannot be keyed, and
/// [`CityPdRegisterError::History`] when it names a member already held.
pub fn in_force(
    record: &CityPdDetentionRecord,
    rng: RngSeedContext<'_>,
    period: u64,
) -> Result<Vec<HeldDetention>, CityPdRegisterError> {
    let mut held = Vec::with_capacity(record.held.len() + 1);
    for row in &record.held {
        if holds(&row.detention, period)? {
            held.push(*row);
        }
    }
    if let Some(pending) = &record.pending {
        let CityPdDecision::Detain(intent) = &pending.decision.decision else {
            return Err(CityPdRegisterError::Decision);
        };
        let target = pending
            .ranking
            .first()
            .ok_or(CityPdRegisterError::Decision)?;
        if intent.resolve_period != period {
            return Err(CityPdRegisterError::Decision);
        }
        if held
            .iter()
            .any(|row| row.detention.participant_id == target.participant_id)
        {
            return Err(CityPdRegisterError::History);
        }
        let draw = babylon_practice_contract::draw_detention_length(
            rng.session,
            rng.seed,
            period,
            target.participant_id,
        )
        .map_err(|_| CityPdRegisterError::Decision)?;
        held.push(HeldDetention {
            detention: Detention::new(target, period, draw),
            drawn: draw.drawn,
        });
    }
    held.sort_by_key(|row| row.detention.participant_id);
    Ok(held)
}

/// The record after City PD's period `period` resolved, before it decides
/// again: the pending detention begun, the meeting's support recorded, the
/// members now free dropped, and the meeting's leads filed.
///
/// `meeting` is the organization's meeting receipt of `period`, if it met.
///
/// # Errors
///
/// As [`in_force`], and [`CityPdRegisterError::History`] when the meeting paid
/// support for a detention the record does not hold.
pub(crate) fn resolve(
    record: &CityPdDetentionRecord,
    rng: RngSeedContext<'_>,
    period: u64,
    meeting: Option<&OrganizerMeetingReceipt>,
    organization_id: u64,
) -> Result<CityPdDetentionRecord, CityPdRegisterError> {
    let mut held = in_force(record, rng, period)?;
    let mut file = record.file.clone();
    if let Some(meeting) = meeting {
        for row in &meeting.detentions {
            if row.answer != DetentionAnswer::PaySupport {
                continue;
            }
            let supported = held
                .iter_mut()
                .find(|held| {
                    held.detention.participant_id == row.item.detention.participant_id
                        && held.detention.from_period == row.item.detention.from_period
                })
                .ok_or(CityPdRegisterError::History)?;
            supported.detention.supported_at = Some(period);
        }
        for lead in &meeting.leads {
            if !file.iter().any(|row| row.lead == *lead) {
                file.push(DocumentedLead {
                    lead: *lead,
                    organization_id,
                    acquired_period: period,
                });
            }
        }
        file.sort_by_key(|row| row.lead);
    }
    let mut in_force_after = Vec::with_capacity(held.len());
    for row in held {
        if holds(&row.detention, period)? {
            in_force_after.push(row);
        }
    }
    Ok(CityPdDetentionRecord {
        terms: record.terms,
        file,
        pending: None,
        held: in_force_after,
    })
}

/// City PD's open cases on the organization, named by the organization.
///
/// A City PD case names the workplace where it documented the organization's
/// public activity, while its file places a member in the organization. An
/// open case on that workplace is the case file that documents the
/// organization (ADR344 R1).
fn organization_cases(cases: &[CityPdCase], subject: &DetentionSubject) -> Vec<CityPdCase> {
    cases
        .iter()
        .filter(|case| {
            case.status == CityPdCaseStatus::Open && case.subject_id == subject.workplace_id
        })
        .map(|case| CityPdCase {
            subject_id: subject.organization_id,
            ..case.clone()
        })
        .collect()
}

/// City PD's detention decision at the end of `period`, or None when it
/// detains no one: the tree does not hold the node that opens the act, no
/// member who is free and not the organizer is documented, or what the
/// tree's turn left of the force's paid time does not cover the price.
///
/// # Errors
///
/// Returns [`CityPdRegisterError::Decision`] when the file or the decision's
/// identity is refused, and [`CityPdRegisterError::Limit`] when a period
/// overflows.
pub(crate) fn decide(
    config: &CityPdConfig,
    cases: &[CityPdCase],
    turn: &StateTreeTurn,
    record: &CityPdDetentionRecord,
    subject: &DetentionSubject,
    period: u64,
) -> Result<Option<PendingDetention>, CityPdRegisterError> {
    use CityPdRegisterError as E;
    let catalog = babylon_practice_contract::state_tree_catalog();
    if !babylon_practice_contract::tags(&catalog, &turn.record.holding)
        .iter()
        .any(|tag| tag.as_str() == DETAIN_KNOWN_ORGANIZER_TAG)
    {
        return Ok(None);
    }
    let resolve_period = period.checked_add(1).ok_or(E::Limit)?;
    let mut file = Vec::new();
    for row in babylon_practice_contract::documented_participants(
        &record.file,
        Some(subject.organizer_member),
    )
    .map_err(|_| E::Decision)?
    {
        let mut free = true;
        for held in &record.held {
            if held.detention.participant_id == row.participant_id
                && holds(&held.detention, resolve_period)?
            {
                free = false;
            }
        }
        if free {
            file.push(row);
        }
    }
    let price = record.terms.price;
    let available = turn.remaining;
    let decision = babylon_practice_contract::decide_detention(
        &organization_cases(cases, subject),
        &file,
        available,
        price,
    )
    .map_err(|_| E::Decision)?;
    let DetentionDecision::Detain { target, ranking } = &decision else {
        return Ok(None);
    };
    let ranking_digest =
        babylon_practice_contract::detention_decision_digest(&decision, available, price);
    let mut intent = CityPdDetentionIntent {
        intent_id: [0; 32],
        schema_version: CITY_PD_DETENTION_SCHEMA_VERSION,
        campaign_id: config.campaign_id,
        actor_id: config.actor_id,
        authority_id: config.authority_id,
        config_digest: babylon_practice_contract::city_pd_config_digest(config)
            .map_err(|_| E::Decision)?,
        target_member_id: target.participant_id,
        organization_id: target.organization_id,
        ranking_digest,
        source_period: period,
        resolve_period,
        price_hours: price.hours,
        price_micros: price.money_micros,
    };
    intent.intent_id =
        babylon_practice_contract::city_pd_detention_intent_id(&intent).map_err(|_| E::Decision)?;
    let mut receipt = CityPdDecisionReceipt {
        decision_id: [0; 32],
        campaign_id: config.campaign_id,
        actor_id: config.actor_id,
        period,
        decision_basis_digest: ranking_digest,
        decision: CityPdDecision::Detain(intent),
    };
    receipt.decision_id =
        babylon_practice_contract::city_pd_decision_id(&receipt).map_err(|_| E::Decision)?;
    Ok(Some(PendingDetention {
        decision: receipt,
        ranking: ranking.clone(),
        available,
    }))
}

/// Check the register's detention record against the register and its period.
///
/// # Errors
///
/// Returns [`CityPdRegisterError::Framing`] for a record with no State tree
/// beside it or a malformed one, [`CityPdRegisterError::Decision`] for a
/// decision of another period, actor or config, or one the tree does not
/// open, and [`CityPdRegisterError::History`] for a lead filed in the future
/// or a held row that does not hold.
pub(crate) fn validate(
    register: &CityPdRegister,
    completed_tick: u64,
) -> Result<(), CityPdRegisterError> {
    use CityPdRegisterError as E;
    let Some(record) = &register.detention else {
        return Ok(());
    };
    let tree = register.state_tree.as_ref().ok_or(E::Framing)?;
    babylon_practice_contract::validate_city_pd_detention_record(record).map_err(|_| E::Framing)?;
    if record
        .file
        .iter()
        .any(|row| row.acquired_period > completed_tick)
    {
        return Err(E::History);
    }
    for row in &record.held {
        if row.detention.from_period > completed_tick || !holds(&row.detention, completed_tick)? {
            return Err(E::History);
        }
    }
    if let Some(pending) = &record.pending {
        let CityPdDecision::Detain(intent) = &pending.decision.decision else {
            return Err(E::Decision);
        };
        let catalog = babylon_practice_contract::state_tree_catalog();
        if pending.decision.period != completed_tick
            || pending.decision.campaign_id != register.config.campaign_id
            || pending.decision.actor_id != register.config.actor_id
            || intent.authority_id != register.config.authority_id
            || intent.config_digest
                != babylon_practice_contract::city_pd_config_digest(&register.config)
                    .map_err(|_| E::Binding)?
            || !babylon_practice_contract::tags(&catalog, &tree.holding)
                .iter()
                .any(|tag| tag.as_str() == DETAIN_KNOWN_ORGANIZER_TAG)
            || pending.ranking.iter().any(|row| {
                !record.file.iter().any(|lead| {
                    lead.lead.member == OrganizationMemberId::from_bytes(row.participant_id)
                })
            })
        {
            return Err(E::Decision);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
    use babylon_practice_contract::{
        DetentionAgendaItem, DetentionTerms, DocumentableLead, EventCost, LiberalActKind,
        OrganizerDetentionAnswerBasis, OrganizerDetentionAnswerRow, PerceivedThreat,
        StateAdoptionDecision, StateTreeMemory, StateTreeRecord, DETENTION_LONGEST_PERIODS,
    };

    use super::super::state_tree_turn;
    use super::super::state_tree_turn::tests as tree_fixture;
    use super::*;

    const ORGANIZATION: u64 = 101;
    const WORKPLACE: u64 = 41;
    const PRICE: EventCost = EventCost {
        hours: 24,
        money_micros: 576_000_000,
    };

    const fn member(tail: u8) -> [u8; 32] {
        let mut identity = [0; 32];
        identity[31] = tail;
        identity
    }

    const SUBJECT: DetentionSubject = DetentionSubject {
        organization_id: ORGANIZATION,
        workplace_id: WORKPLACE,
        organizer_member: member(1),
    };

    const fn lead(tail: u8, kind: LiberalActKind, evidence: u8) -> DocumentableLead {
        DocumentableLead {
            member: OrganizationMemberId::from_bytes(member(tail)),
            kind,
            evidence: [evidence; 32],
        }
    }

    fn filed(leads: &[DocumentableLead]) -> CityPdDetentionRecord {
        let mut record = CityPdDetentionRecord::opening(DetentionTerms {
            price: PRICE,
            support_micros: 40_000_000,
        });
        record.file = leads
            .iter()
            .map(|lead| DocumentedLead {
                lead: *lead,
                organization_id: ORGANIZATION,
                acquired_period: 1,
            })
            .collect();
        record.file.sort_by_key(|row| row.lead);
        record
    }

    /// Member 3 named by one lead, member 5 by two, and the organizer by three.
    fn file() -> CityPdDetentionRecord {
        filed(&[
            lead(1, LiberalActKind::LooseTalk, 1),
            lead(1, LiberalActKind::LooseTalk, 2),
            lead(1, LiberalActKind::ActedWithoutDecision, 3),
            lead(3, LiberalActKind::LooseTalk, 4),
            lead(5, LiberalActKind::LooseTalk, 5),
            lead(5, LiberalActKind::ActedWithoutDecision, 6),
        ])
    }

    /// A turn of period 2 in which the State, its threat grown, adopts the detention node.
    fn adopting_turn(positions: u64) -> StateTreeTurn {
        let turn = state_tree_turn::state_tree_turn(
            &tree_fixture::config(positions),
            &tree_fixture::open_cases(1),
            &tree_fixture::opening(),
            2,
            2,
        )
        .expect("a turn");
        assert!(matches!(turn.decision, StateAdoptionDecision::Adopt(_)));
        turn
    }

    fn decided(record: &CityPdDetentionRecord) -> Option<PendingDetention> {
        decide(
            &tree_fixture::config(3529),
            &tree_fixture::open_cases(1),
            &adopting_turn(3529),
            record,
            &SUBJECT,
            2,
        )
        .expect("a decision")
    }

    fn with_seed<T>(read: impl FnOnce(RngSeedContext<'_>) -> T) -> T {
        let session = ReplaySessionId::try_from("city-pd-detention").expect("a session");
        read(RngSeedContext {
            session: &session,
            seed: ReplaySeed::new(319),
        })
    }

    #[test]
    fn city_pd_detains_no_one_until_the_tree_holds_the_node_that_opens_the_act() {
        let cases = tree_fixture::open_cases(1);
        let remembered = StateTreeRecord {
            memory: StateTreeMemory::after_adoption(PerceivedThreat::from_city_pd(&cases, 2, 0), 0),
            ..tree_fixture::opening()
        };
        let holding = state_tree_turn::state_tree_turn(
            &tree_fixture::config(3529),
            &cases,
            &remembered,
            2,
            2,
        )
        .expect("a turn");
        assert!(matches!(holding.decision, StateAdoptionDecision::Hold(_)));
        let pending = decide(
            &tree_fixture::config(3529),
            &cases,
            &holding,
            &file(),
            &SUBJECT,
            2,
        )
        .expect("a decision");
        assert_eq!(pending, None, "the root alone does not open the act");
    }

    #[test]
    fn city_pd_decides_to_detain_the_best_documented_member_who_is_not_the_organizer() {
        let mut record = file();
        let pending = decided(&record).expect("the tree holds the node and a member is filed");
        let CityPdDecision::Detain(intent) = &pending.decision.decision else {
            panic!("a detention decision");
        };
        assert_eq!(intent.schema_version, CITY_PD_DETENTION_SCHEMA_VERSION);
        assert_eq!(intent.target_member_id, member(5));
        assert_eq!(intent.organization_id, ORGANIZATION);
        assert_eq!((intent.source_period, intent.resolve_period), (2, 3));
        assert_eq!((intent.price_hours, intent.price_micros), (24, 576_000_000));
        assert_eq!(
            pending
                .ranking
                .iter()
                .map(|row| (row.participant_id, row.documented_ties))
                .collect::<Vec<_>>(),
            vec![(member(5), 2), (member(3), 1)],
            "the organizer, though the best documented, is not in the ranking"
        );
        let turn = adopting_turn(3529);
        assert_eq!(
            pending.available, turn.remaining,
            "the force pays from what the tree's upkeep and adoption left of its paid time"
        );
        assert!(turn.remaining.hours < turn.available.hours);
        record.pending = Some(pending);
        babylon_practice_contract::validate_city_pd_detention_record(&record)
            .expect("the decision is one the record's own terms and file make");
    }

    #[test]
    fn city_pd_detains_no_one_when_only_the_organizer_is_filed_or_no_case_is_open() {
        let organizer_alone = filed(&[lead(1, LiberalActKind::LooseTalk, 1)]);
        assert_eq!(decided(&organizer_alone), None);
        assert_eq!(decided(&filed(&[])), None);
        let mut closed = tree_fixture::open_cases(1);
        closed[0].status = CityPdCaseStatus::Closed;
        let pending = decide(
            &tree_fixture::config(3529),
            &closed,
            &adopting_turn(3529),
            &file(),
            &SUBJECT,
            2,
        )
        .expect("a decision");
        assert_eq!(pending, None, "no open case documents the organization");
    }

    #[test]
    fn a_force_that_cannot_pay_the_price_detains_no_one() {
        let mut record = file();
        record.terms.price.hours = adopting_turn(3529).remaining.hours + 1;
        assert_eq!(decided(&record), None);
        record.terms.price = EventCost {
            hours: 0,
            money_micros: adopting_turn(3529).remaining.money_micros + 1,
        };
        assert_eq!(decided(&record), None);
    }

    #[test]
    fn a_member_still_held_when_the_decision_resolves_is_not_picked_again() {
        let mut record = file();
        record.held = vec![HeldDetention {
            detention: Detention {
                participant_id: member(5),
                organization_id: ORGANIZATION,
                from_period: 2,
                periods: 2,
                supported_at: None,
            },
            drawn: 1,
        }];
        let pending = decided(&record).expect("member 3 is free");
        assert_eq!(pending.ranking.len(), 1);
        assert_eq!(pending.ranking[0].participant_id, member(3));
        record.held[0].detention.periods = 1;
        record.held[0].drawn = 0;
        let pending = decided(&record).expect("member 5 is free again in period 3");
        assert_eq!(pending.ranking[0].participant_id, member(5));
    }

    #[test]
    fn the_length_is_drawn_when_the_decision_resolves_and_a_replay_draws_it_again() {
        let mut record = file();
        record.pending = decided(&record);
        let held = with_seed(|rng| in_force(&record, rng, 3)).expect("the detention begins");
        let [row] = held.as_slice() else {
            panic!("one detention is in force");
        };
        assert_eq!(row.detention.participant_id, member(5));
        assert_eq!(row.detention.from_period, 3);
        assert!((1..=DETENTION_LONGEST_PERIODS).contains(&row.detention.periods));
        assert_eq!(
            row.detention.periods,
            row.drawn % DETENTION_LONGEST_PERIODS + 1
        );
        assert_eq!(
            with_seed(|rng| in_force(&record, rng, 3)).expect("a replay"),
            held
        );
        assert_eq!(
            with_seed(|rng| in_force(&record, rng, 4)),
            Err(CityPdRegisterError::Decision),
            "a decision resolves only in the period it names"
        );

        let resolved = with_seed(|rng| resolve(&record, rng, 3, None, ORGANIZATION))
            .expect("City PD's period resolves");
        assert_eq!(resolved.pending, None);
        assert_eq!(resolved.held, held);
        assert_eq!(resolved.file, record.file);
        // The member stays on the record while held, and leaves it when free.
        let mut current = resolved;
        for period in 4..3 + row.detention.periods {
            current = with_seed(|rng| resolve(&current, rng, period, None, ORGANIZATION))
                .expect("a later period");
            assert_eq!(current.held, held, "still held in period {period}");
        }
        let free =
            with_seed(|rng| resolve(&current, rng, 3 + row.detention.periods, None, ORGANIZATION))
                .expect("the release period");
        assert_eq!(free.held.len(), 0);
    }

    fn meeting(
        period: u64,
        leads: Vec<DocumentableLead>,
        detentions: Vec<OrganizerDetentionAnswerRow>,
    ) -> OrganizerMeetingReceipt {
        OrganizerMeetingReceipt {
            receipt_id: [1; 32],
            period,
            decision_digest: [2; 32],
            first_ordinal: 0,
            choices: vec![],
            hours_spent: 0,
            time_use: vec![],
            leads,
            split_pressures: vec![],
            membership: vec![],
            invitations: vec![],
            assigned_work: vec![],
            acts: vec![],
            detentions,
        }
    }

    #[test]
    fn a_meetings_leads_are_filed_once_and_are_the_members_city_pd_knows() {
        let record = filed(&[lead(3, LiberalActKind::LooseTalk, 4)]);
        assert_eq!(record.known_members(), 1);
        let receipt = meeting(
            2,
            vec![
                lead(3, LiberalActKind::LooseTalk, 4),
                lead(5, LiberalActKind::ActedWithoutDecision, 6),
            ],
            vec![],
        );
        let next = with_seed(|rng| resolve(&record, rng, 2, Some(&receipt), ORGANIZATION))
            .expect("City PD's period resolves");
        assert_eq!(
            next.file.len(),
            2,
            "a lead already filed is not filed twice"
        );
        assert_eq!(next.file[1].lead, receipt.leads[1]);
        assert_eq!(next.file[1].acquired_period, 2);
        assert_eq!(next.file[1].organization_id, ORGANIZATION);
        assert_eq!(next.known_members(), 2);
        let unmet = with_seed(|rng| resolve(&record, rng, 2, None, ORGANIZATION))
            .expect("a period with no meeting");
        assert_eq!(
            unmet.file, record.file,
            "with no lead the file does not grow"
        );
    }

    #[test]
    fn support_the_meeting_paid_releases_the_member_one_period_early() {
        let unsupported = Detention {
            participant_id: member(5),
            organization_id: ORGANIZATION,
            from_period: 3,
            periods: 3,
            supported_at: None,
        };
        let mut record = file();
        record.held = vec![HeldDetention {
            detention: unsupported,
            drawn: 2,
        }];
        let answer = |answer, basis| {
            meeting(
                4,
                vec![],
                vec![OrganizerDetentionAnswerRow {
                    item: DetentionAgendaItem {
                        detention: unsupported,
                        meeting_period: 4,
                        support_micros: 40_000_000,
                    },
                    answer,
                    basis,
                }],
            )
        };
        let absorbed = answer(
            DetentionAnswer::Absorb,
            OrganizerDetentionAnswerBasis::NotOrdered,
        );
        let next = with_seed(|rng| resolve(&record, rng, 4, Some(&absorbed), ORGANIZATION))
            .expect("an absorbed detention");
        assert_eq!(next.held[0].detention, unsupported);

        let paid = answer(
            DetentionAnswer::PaySupport,
            OrganizerDetentionAnswerBasis::Ordered,
        );
        let next = with_seed(|rng| resolve(&record, rng, 4, Some(&paid), ORGANIZATION))
            .expect("a supported detention");
        assert_eq!(next.held[0].detention.supported_at, Some(4));
        assert_eq!(next.held[0].detention.release_period(), Ok(5));
        let after = with_seed(|rng| resolve(&next, rng, 5, None, ORGANIZATION))
            .expect("the period it would still have been held in");
        assert!(
            after.held.is_empty(),
            "free in period 5 rather than period 6"
        );

        record.held.clear();
        assert_eq!(
            with_seed(|rng| resolve(&record, rng, 4, Some(&paid), ORGANIZATION)),
            Err(CityPdRegisterError::History),
            "support names a detention City PD holds"
        );
    }
}
