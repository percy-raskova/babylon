//! City PD's detention act in its period (ADR344 R1 and R2, PER-385).
//!
//! The act opens once the State's tree holds the node that sets the
//! `state-detain-known-organizer` tag. City PD ranks the people in its file,
//! excluding the organizer and anyone already held. If it can pay, it detains
//! the first person whose public acts outnumber the new ties it learned
//! through them in the last three periods (ADR422 M2). If nobody qualifies,
//! it watches. The next period draws the length for the person named in the
//! decision. The register keeps the detention until that person is free.
//!
//! Two things feed the file: the leads the organization's monthly meeting
//! left when it let an act slide, and each public-venue record City PD holds
//! as a case that the organization's roster shows to name a member, by the
//! record's digest or by the organizer receipt the record publishes. Nothing
//! else documents a member here.
//!
//! Once the State holds the fusion center and federal charges, the state force
//! and the federal force weigh the same pooled file at the same close, highest
//! tier first, each taking a member no force before it took (ADR347 C.4). Each
//! force's watch or decision is kept on the record beside City PD's, and the
//! detentions of all three share its held rows.
//!
//! The organizer's period runs before City PD's in a tick, so it reads the
//! detentions in force through [`in_force`], which draws the length of each
//! that begins in the period exactly as City PD's own resolution does.

use std::collections::BTreeSet;

use babylon_kernel::replay::RngSeedContext;
use babylon_practice_contract::{
    CityPdCase, CityPdCaseSource, CityPdCaseStatus, CityPdConfig, CityPdDecision,
    CityPdDecisionReceipt, CityPdDetentionIntent, CityPdDetentionRecord, Detention,
    DetentionAnswer, DetentionDecision, DetentionHold, DetentionWatch, DocumentedLead,
    DocumentedParticipant, DocumentedRecord, EventCost, ForceDetentionChoice,
    ForceDetentionDecision, ForceKind, ForceWeighing, HeldDetention, OrganizationMemberId,
    OrganizationRoster, OrganizerConfig, OrganizerMeetingReceipt, OrganizerState, PendingDetention,
    RankedParticipant, StateForces, StateTreeRecord, CITY_PD_DETENTION_SCHEMA_VERSION,
    DETENTION_WEIGHING_ORDER,
};

use super::state_tree_turn::StateTreeTurn;
use super::{CityPdRegister, CityPdRegisterError};

/// What City PD reads of the organization when it decides a detention.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetentionSubject {
    /// The organization's actor identity.
    pub organization_id: u64,
    /// The workplace that City PD's cases on the organization name as their subject.
    pub workplace_id: u64,
    /// The roster identity of the organization's organizer, whom City PD never detains.
    pub organizer_member: [u8; 32],
    /// The roster identities of the organization's members as the period left them, organizer
    /// included: someone the file names who is not among them has left, and the forces weigh
    /// them after every current member (the Director's ruling of 2026-12-16). None where no
    /// roster is read, and then everyone the file names is a member.
    pub members: Option<BTreeSet<[u8; 32]>>,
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
            members: Some(
                book.roster
                    .members()
                    .map(|member| member.id.to_bytes())
                    .collect(),
            ),
        })
    }
}

fn holds(detention: &Detention, period: u64) -> Result<bool, CityPdRegisterError> {
    detention
        .holds(period)
        .map_err(|_| CityPdRegisterError::Limit)
}

/// The detention `kind` decided for `period`, begun on the member the decision names, who need not
/// lead the ranking (ADR422): its length drawn from the campaign's seed under the force's own stream.
fn begin(
    kind: ForceKind,
    pending: &PendingDetention,
    rng: RngSeedContext<'_>,
    period: u64,
) -> Result<HeldDetention, CityPdRegisterError> {
    let CityPdDecision::Detain(intent) = &pending.decision.decision else {
        return Err(CityPdRegisterError::Decision);
    };
    let target = pending
        .ranking
        .iter()
        .find(|row| row.participant_id == intent.target_member_id)
        .ok_or(CityPdRegisterError::Decision)?;
    if intent.resolve_period != period {
        return Err(CityPdRegisterError::Decision);
    }
    let draw = babylon_practice_contract::draw_force_detention_length(
        kind,
        rng.session,
        rng.seed,
        period,
        target.participant_id,
    )
    .map_err(|_| CityPdRegisterError::Decision)?;
    Ok(HeldDetention {
        detention: Detention::by(kind, target, period, draw),
        drawn: draw.drawn,
        outcome_event: None,
    })
}

/// Each detention the record decided for the next period, with the force that decided it:
/// City PD's, then each force's above it in force order.
pub(crate) fn pending_detentions(
    record: &CityPdDetentionRecord,
) -> impl Iterator<Item = (ForceKind, &PendingDetention)> {
    record
        .pending
        .iter()
        .map(|pending| (ForceKind::CityPd, pending))
        .chain(record.forces.iter().filter_map(|choice| {
            choice
                .pending
                .as_ref()
                .map(|pending| (choice.force, pending))
        }))
}

/// The detentions in force in `period`, in member order: those the record
/// holds that still hold, and each one a force decided for `period`, whose
/// length is drawn here from the campaign's seed.
///
/// # Errors
///
/// Returns [`CityPdRegisterError::Decision`] when a decision of the record is
/// not a detention of `period` or its draw cannot be keyed, and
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
    for (kind, pending) in pending_detentions(record) {
        let begun = begin(kind, pending, rng, period)?;
        if held
            .iter()
            .any(|row| row.detention.participant_id == begun.detention.participant_id)
        {
            return Err(CityPdRegisterError::History);
        }
        held.push(begun);
    }
    held.sort_by_key(|row| row.detention.participant_id);
    Ok(held)
}

/// The members a force holds in `period`, read at the close before it: include those still
/// detained by order or captured in an engagement, and those due to enter detention in `period`.
/// A new detention holds for its first period regardless of the length drawn later.
///
/// # Errors
///
/// Returns [`CityPdRegisterError::Limit`] when a release period overflows, and
/// [`CityPdRegisterError::Decision`] for a decision with no one ranked.
pub(crate) fn held_in(
    record: &CityPdDetentionRecord,
    period: u64,
) -> Result<BTreeSet<[u8; 32]>, CityPdRegisterError> {
    let mut held = BTreeSet::new();
    for row in record.held.iter().chain(&record.captured) {
        if holds(&row.detention, period)? {
            held.insert(row.detention.participant_id);
        }
    }
    for (_, pending) in pending_detentions(record) {
        let CityPdDecision::Detain(intent) = &pending.decision.decision else {
            return Err(CityPdRegisterError::Decision);
        };
        if intent.resolve_period == period {
            held.insert(intent.target_member_id);
        }
    }
    Ok(held)
}

/// What City PD reads of the organization when its period resolves.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OrganizationPeriodFile<'a> {
    pub(crate) organization_id: u64,
    /// The organization's meeting receipt of the period, if it met.
    pub(crate) meeting: Option<&'a OrganizerMeetingReceipt>,
    /// The organization's roster as the period left it.
    pub(crate) roster: &'a OrganizationRoster,
    /// The members City PD took in the engagement the organization fought this period and
    /// lost (Contact), in member order.
    pub(crate) captured: &'a [OrganizationMemberId],
}

/// The organizer receipt `case`'s public record publishes, when a paid visit read that record
/// at the venue.
///
/// City PD opens such a case only when its paid visit reads a record the venue published
/// (`city_pd_execution`), and the register refuses a case whose receipt is not the one its
/// venue record carries (`validate_city_pd_venue`). The case's source kind and its witness
/// of that visit are the marks of both here, so a receipt the venue never published, or one
/// no visit read, documents no one.
fn published_receipt(case: &CityPdCase) -> Option<[u8; 32]> {
    (case.source_kind == CityPdCaseSource::ObservedOrganizerReceipt
        && case.case_source_witness_id.is_some())
    .then_some(case.source_receipt_id)
    .flatten()
}

/// File each public record City PD holds as a case under each member the
/// roster shows it to name, from `period` when the file does not have it yet.
///
/// The roster shows a record to name a member when the member is named by the record's own
/// digest or by the organizer receipt the record publishes. Either way the file has one row
/// for the member and the record, under the record's digest, so a member both name is
/// documented once.
fn file_records(
    records: &mut Vec<DocumentedRecord>,
    cases: &[CityPdCase],
    roster: &OrganizationRoster,
    period: u64,
) {
    let mut filed: BTreeSet<_> = records.iter().map(|row| (row.member, row.record)).collect();
    for member in roster.members() {
        for case in cases {
            let named = member.named_by.contains(&case.source_id)
                || published_receipt(case)
                    .is_some_and(|receipt| member.named_by.contains(&receipt));
            if named && filed.insert((member.id, case.source_id)) {
                records.push(DocumentedRecord {
                    member: member.id,
                    record: case.source_id,
                    organization_id: roster.organization(),
                    acquired_period: period,
                });
            }
        }
    }
    records.sort_by_key(|row| (row.member, row.record));
}

/// The record after City PD's period `period` resolved, before it decides
/// again: the pending detention begun, the meeting's support recorded, the
/// members now free dropped, the meeting's leads filed, and the captured
/// public records that name a member filed under that member.
///
/// `cases` are City PD's cases after the period's visit, and `organization`
/// is what it reads of the organization, when the campaign has one.
///
/// # Errors
///
/// As [`in_force`], and [`CityPdRegisterError::History`] when the meeting paid
/// support for a detention the record does not hold.
pub(crate) fn resolve(
    record: &CityPdDetentionRecord,
    rng: RngSeedContext<'_>,
    period: u64,
    cases: &[CityPdCase],
    organization: Option<&OrganizationPeriodFile<'_>>,
) -> Result<CityPdDetentionRecord, CityPdRegisterError> {
    let mut held = in_force(record, rng, period)?;
    let mut file = record.file.clone();
    let mut records = record.records.clone();
    if let Some(organization) = organization {
        file_records(&mut records, cases, organization.roster, period);
    }
    let organization_id = organization.map_or(0, |organization| organization.organization_id);
    if let Some(meeting) = organization.and_then(|organization| organization.meeting) {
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
    // The first detention each force begins is kept after its member is free, for the State's
    // tree to read (the Director's ruling of 2026-12-16).
    let mut first_detentions = record.first_detentions.clone();
    for row in &held {
        if row.detention.from_period == period {
            first_detentions
                .entry(row.detention.force_kind())
                .or_insert(period);
        }
    }
    let mut in_force_after = Vec::with_capacity(held.len());
    for row in held {
        if holds(&row.detention, period)? {
            in_force_after.push(row);
        }
    }
    let mut captured = Vec::with_capacity(record.captured.len());
    for row in &record.captured {
        if holds(&row.detention, period)? || row.detention.from_period > period {
            captured.push(*row);
        }
    }
    if let Some(organization) = organization {
        take_captured(
            &mut captured,
            &in_force_after,
            organization,
            rng,
            period.checked_add(1).ok_or(CityPdRegisterError::Limit)?,
        )?;
    }
    Ok(CityPdDetentionRecord {
        terms: record.terms,
        file,
        records,
        watch: None,
        pending: None,
        held: in_force_after,
        forces: Vec::new(),
        captured,
        first_detentions,
    })
}

/// Hold each member the organization's engagement of the period lost to capture (Contact) from
/// `from_period`, for a length drawn under City PD's own stream, unless the member has left the
/// roster, is its organizer, or is already held.
fn take_captured(
    captured: &mut Vec<HeldDetention>,
    held: &[HeldDetention],
    organization: &OrganizationPeriodFile<'_>,
    rng: RngSeedContext<'_>,
    from_period: u64,
) -> Result<(), CityPdRegisterError> {
    let organizer = organization.roster.organizer().id;
    for member in organization.captured {
        let participant_id = member.to_bytes();
        if *member == organizer
            || organization.roster.member(*member).is_none()
            || held
                .iter()
                .chain(captured.iter())
                .any(|row| row.detention.participant_id == participant_id)
        {
            continue;
        }
        let draw = babylon_practice_contract::draw_force_detention_length(
            ForceKind::CityPd,
            rng.session,
            rng.seed,
            from_period,
            participant_id,
        )
        .map_err(|_| CityPdRegisterError::Decision)?;
        captured.push(HeldDetention {
            detention: Detention {
                participant_id,
                organization_id: organization.organization_id,
                from_period,
                periods: draw.periods,
                supported_at: None,
                force: None,
            },
            drawn: draw.drawn,
            outcome_event: None,
        });
    }
    captured.sort_by_key(|row| row.detention.participant_id);
    Ok(())
}

/// The members City PD holds from an engagement in `period` (Contact), in member order.
///
/// # Errors
///
/// [`CityPdRegisterError::Limit`] when a release period overflows.
pub(crate) fn captured_in_force(
    record: &CityPdDetentionRecord,
    period: u64,
) -> Result<Vec<Detention>, CityPdRegisterError> {
    let mut held = Vec::with_capacity(record.captured.len());
    for row in &record.captured {
        if holds(&row.detention, period)? {
            held.push(row.detention);
        }
    }
    Ok(held)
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

/// What the forces chose at the end of a period: City PD's detention, watch or neither, and
/// the watch or detention of each force above it that chose one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DetentionChoice {
    pub(crate) pending: Option<PendingDetention>,
    pub(crate) watch: Option<DetentionWatch>,
    pub(crate) forces: Vec<ForceDetentionChoice>,
}

/// Whether the State's tree holds the tag that opens `kind`'s detention act.
fn opens(tree: &StateTreeRecord, kind: ForceKind) -> bool {
    let catalog = babylon_practice_contract::state_tree_catalog();
    babylon_practice_contract::tags(&catalog, &tree.holding)
        .iter()
        .any(|tag| tag.as_str() == kind.detention_tag())
}

/// The forces that weigh members at the end of the turn, in weighing order: each whose tag the
/// tree holds and whose act the campaign authors, with what the turn left of its paid time.
/// City PD's price is its record's terms; a force above it weighs only where the campaign
/// carries it with its detention terms.
fn weighing_forces(
    turn: &StateTreeTurn,
    forces: &StateForces,
    record: &CityPdDetentionRecord,
) -> Vec<ForceWeighing> {
    DETENTION_WEIGHING_ORDER
        .into_iter()
        .filter(|kind| opens(&turn.record, *kind))
        .filter_map(|kind| {
            let (available, price) = match kind {
                ForceKind::CityPd => (turn.remaining, record.terms.price),
                kind => (turn.remaining_of(kind), forces.get(kind)?.detention?.price),
            };
            Some(ForceWeighing {
                kind,
                available,
                price,
            })
        })
        .collect()
}

/// The receipt of a decision to detain `target`, by the force whose actor is `actor_id`,
/// bound to City PD's register, which holds the pooled file.
fn detention_receipt(
    config: &CityPdConfig,
    actor_id: u64,
    target: &RankedParticipant,
    ranking_digest: [u8; 32],
    price: EventCost,
    period: u64,
) -> Result<CityPdDecisionReceipt, CityPdRegisterError> {
    use CityPdRegisterError as E;
    let mut intent = CityPdDetentionIntent {
        intent_id: [0; 32],
        schema_version: CITY_PD_DETENTION_SCHEMA_VERSION,
        campaign_id: config.campaign_id,
        actor_id,
        authority_id: config.authority_id,
        config_digest: babylon_practice_contract::city_pd_config_digest(config)
            .map_err(|_| E::Decision)?,
        target_member_id: target.participant_id,
        organization_id: target.organization_id,
        ranking_digest,
        source_period: period,
        resolve_period: period.checked_add(1).ok_or(E::Limit)?,
        price_hours: price.hours,
        price_micros: price.money_micros,
    };
    intent.intent_id =
        babylon_practice_contract::city_pd_detention_intent_id(&intent).map_err(|_| E::Decision)?;
    let mut receipt = CityPdDecisionReceipt {
        decision_id: [0; 32],
        campaign_id: config.campaign_id,
        actor_id,
        period,
        decision_basis_digest: ranking_digest,
        decision: CityPdDecision::Detain(intent),
        roll: None,
    };
    receipt.decision_id =
        babylon_practice_contract::city_pd_decision_id(&receipt).map_err(|_| E::Decision)?;
    Ok(receipt)
}

/// The members of the file who are free when a decision of `period` would resolve: those the
/// forces still pursue at the close of `period`, each marked a member or a former member by the
/// subject's roster (the Director's rulings of 2026-12-16 and 2026-12-17).
fn free_members(
    record: &CityPdDetentionRecord,
    subject: &DetentionSubject,
    period: u64,
) -> Result<Vec<DocumentedParticipant>, CityPdRegisterError> {
    use CityPdRegisterError as E;
    let resolve_period = period.checked_add(1).ok_or(E::Limit)?;
    let mut file = Vec::new();
    for row in babylon_practice_contract::documented_participants(
        &record.file,
        &record.records,
        Some(subject.organizer_member),
        subject.members.as_ref(),
        period,
    )
    .map_err(E::Detention)?
    {
        let mut free = true;
        for held in record.held.iter().chain(&record.captured) {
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
    Ok(file)
}

/// What `decided` leaves on the record: the force's watch, or its decision to detain bound as a
/// receipt, or None when it held for want of anyone or of paid time.
fn force_choice(
    config: &CityPdConfig,
    forces: &StateForces,
    decided: &ForceDetentionDecision,
    weighing: &[ForceWeighing],
    period: u64,
) -> Result<Option<ForceDetentionChoice>, CityPdRegisterError> {
    use CityPdRegisterError as E;
    let (watch, pending) = match &decided.decision {
        DetentionDecision::Detain { target, ranking } => {
            let force = weighing
                .iter()
                .find(|force| force.kind == decided.kind)
                .ok_or(E::Decision)?;
            let ranking_digest = babylon_practice_contract::force_detention_decision_digest(
                decided.kind,
                &decided.decision,
                force.available,
                force.price,
            );
            let actor_id = match decided.kind {
                ForceKind::CityPd => config.actor_id,
                kind => forces.get(kind).ok_or(E::Decision)?.actor_id,
            };
            let decision = detention_receipt(
                config,
                actor_id,
                target,
                ranking_digest,
                force.price,
                period,
            )?;
            let pending = PendingDetention {
                decision,
                ranking: ranking.clone(),
                available: force.available,
            };
            (None, Some(pending))
        }
        DetentionDecision::Hold {
            reason: DetentionHold::Watching,
            ranking,
        } => (
            Some(DetentionWatch {
                period,
                ranking: ranking.clone(),
            }),
            None,
        ),
        DetentionDecision::Hold { .. } => return Ok(None),
    };
    Ok(Some(ForceDetentionChoice {
        force: decided.kind,
        watch,
        pending,
    }))
}

/// The forces' detention choices at the end of `period` (ADR347 C.4).
///
/// Each force weighs only once the tree holds the node that opens its act: City PD from
/// detain-known-organizers, the state force from the fusion center and the federal force from
/// federal charges, and a force above City PD only where the campaign carries it. They weigh
/// in [`DETENTION_WEIGHING_ORDER`], from the members of City PD's pooled file who are free and
/// not the organizer, each from what the tree's turn left of its own paid time. A force
/// watches while watching still yields, detains when it can pay, and otherwise holds; a force
/// that watches or detains takes its member, so no force after it weighs that member. Before
/// the fusion center, City PD weighs alone, as it did before the other forces.
///
/// # Errors
///
/// Returns [`CityPdRegisterError::Decision`] when the file or the decision's
/// identity is refused, and [`CityPdRegisterError::Limit`] when a period
/// overflows.
pub(crate) fn decide(
    config: &CityPdConfig,
    forces: &StateForces,
    cases: &[CityPdCase],
    turn: &StateTreeTurn,
    record: &CityPdDetentionRecord,
    subject: &DetentionSubject,
    period: u64,
) -> Result<DetentionChoice, CityPdRegisterError> {
    use CityPdRegisterError as E;
    let weighing = weighing_forces(turn, forces, record);
    if weighing.is_empty() {
        return Ok(DetentionChoice::default());
    }
    let file = free_members(record, subject, period)?;
    let decisions = babylon_practice_contract::decide_force_detentions(
        &organization_cases(cases, subject),
        &file,
        &weighing,
    )
    .map_err(|_| E::Decision)?;
    let mut choice = DetentionChoice::default();
    for decided in &decisions {
        let Some(chosen) = force_choice(config, forces, decided, &weighing, period)? else {
            continue;
        };
        if chosen.force == ForceKind::CityPd {
            choice.watch = chosen.watch;
            choice.pending = chosen.pending;
        } else {
            choice.forces.push(chosen);
        }
    }
    choice.forces.sort_by_key(|row| row.force);
    Ok(choice)
}

/// Check the register's detention record against the register and its period.
///
/// # Errors
///
/// Returns [`CityPdRegisterError::Framing`] for a record with no State tree
/// beside it, [`CityPdRegisterError::Detention`] for an invalid file,
/// [`CityPdRegisterError::Decision`] for a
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
    babylon_practice_contract::validate_city_pd_detention_record(record).map_err(E::Detention)?;
    if record
        .file
        .iter()
        .any(|row| row.acquired_period > completed_tick)
        || record
            .records
            .iter()
            .any(|row| row.acquired_period > completed_tick)
    {
        return Err(E::History);
    }
    let filed = |ranking: &[RankedParticipant]| {
        ranking.iter().all(|row| {
            let member = OrganizationMemberId::from_bytes(row.participant_id);
            record
                .file
                .binary_search_by_key(&member, |row| row.lead.member)
                .is_ok()
                || record
                    .records
                    .binary_search_by_key(&member, |row| row.member)
                    .is_ok()
        })
    };
    if let Some(watch) = &record.watch {
        if watch.period != completed_tick
            || !opens(tree, ForceKind::CityPd)
            || !filed(&watch.ranking)
        {
            return Err(E::Decision);
        }
    }
    for row in &record.held {
        if row.detention.from_period > completed_tick || !holds(&row.detention, completed_tick)? {
            return Err(E::History);
        }
    }
    // An engagement's captive is held from the period after the engagement, by City PD alone,
    // and never beside a force's detention of the same member.
    for row in &record.captured {
        let waiting = row.detention.from_period == completed_tick.saturating_add(1);
        if row.detention.force.is_some()
            || !(waiting || holds(&row.detention, completed_tick)?)
            || record
                .held
                .iter()
                .any(|held| held.detention.participant_id == row.detention.participant_id)
        {
            return Err(E::History);
        }
    }
    if record
        .first_detentions
        .values()
        .any(|first| *first > completed_tick)
    {
        return Err(E::History);
    }
    let config_digest = babylon_practice_contract::city_pd_config_digest(&register.config)
        .map_err(|_| E::Binding)?;
    for (kind, pending) in pending_detentions(record) {
        let CityPdDecision::Detain(intent) = &pending.decision.decision else {
            return Err(E::Decision);
        };
        // City PD's decision names City PD; a force above it names its own actor.
        let actor_bound =
            (kind == ForceKind::CityPd) == (pending.decision.actor_id == register.config.actor_id);
        if pending.decision.period != completed_tick
            || pending.decision.campaign_id != register.config.campaign_id
            || !actor_bound
            || intent.authority_id != register.config.authority_id
            || intent.config_digest != config_digest
            || !opens(tree, kind)
            || !filed(&pending.ranking)
        {
            return Err(E::Decision);
        }
    }
    for choice in &record.forces {
        if let Some(watch) = &choice.watch {
            if watch.period != completed_tick
                || !opens(tree, choice.force)
                || !filed(&watch.ranking)
            {
                return Err(E::Decision);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
    use babylon_practice_contract::{
        DetentionAgendaItem, DetentionTerms, DocumentableLead, EventCost, LiberalActKind,
        MemberRole, OrganizationMember, OrganizerDetentionAnswerBasis, OrganizerDetentionAnswerRow,
        PerceivedThreat, StateAdoptionDecision, StateForces, StateTreeMemory, StateTreeRecord,
        DETENTION_LONGEST_PERIODS, DETENTION_WATCH_PERIODS, PUBLIC_ACT_MEMORY_PERIODS,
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
        members: None,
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
            support_hourly_micros: 5_000_000,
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

    /// Member 3 acted in public once, member 5 twice, and the organizer is named by three leads.
    fn file() -> CityPdDetentionRecord {
        filed(&[
            lead(1, LiberalActKind::LooseTalk, 1),
            lead(1, LiberalActKind::LooseTalk, 2),
            lead(1, LiberalActKind::ActedWithoutDecision, 3),
            lead(3, LiberalActKind::ActedWithoutDecision, 4),
            lead(5, LiberalActKind::ActedWithoutDecision, 5),
            lead(5, LiberalActKind::ActedWithoutDecision, 6),
        ])
    }

    /// A turn of period 2 in which the State, its threat grown, adopts the detention node.
    fn adopting_turn(positions: u64) -> StateTreeTurn {
        let turn = state_tree_turn::state_tree_turn(
            &tree_fixture::config(positions),
            &StateForces::default(),
            &tree_fixture::open_cases(1),
            &tree_fixture::opening(),
            2,
            &BTreeSet::new(),
            2,
        )
        .expect("a turn");
        assert!(matches!(turn.decision, StateAdoptionDecision::Adopt(_)));
        turn
    }

    fn decided(record: &CityPdDetentionRecord) -> Option<PendingDetention> {
        chosen(record, 2).pending
    }

    /// City PD's choice at the close of `period`, the tree holding the node that opens the act.
    fn chosen(record: &CityPdDetentionRecord, period: u64) -> DetentionChoice {
        chosen_for(record, &SUBJECT, period)
    }

    /// City PD's choice on `subject` at the close of `period`, as [`chosen`] makes it.
    fn chosen_for(
        record: &CityPdDetentionRecord,
        subject: &DetentionSubject,
        period: u64,
    ) -> DetentionChoice {
        decide(
            &tree_fixture::config(3529),
            &StateForces::default(),
            &tree_fixture::open_cases(1),
            &adopting_turn(3529),
            record,
            subject,
            period,
        )
        .expect("a decision")
    }

    /// A roster of the organizer and members 3 and 5 as supporters, each named by `named`.
    fn roster(named: &[(u8, [u8; 32])]) -> OrganizationRoster {
        let mut members = BTreeMap::new();
        for (tail, role) in [
            (1, MemberRole::Organizer),
            (3, MemberRole::Supporter),
            (5, MemberRole::Supporter),
        ] {
            let mut row = OrganizationMember::new(ORGANIZATION, [tail; 32], 0, role, 8);
            row.named_by = named
                .iter()
                .filter(|(member, _)| *member == tail)
                .map(|(_, record)| *record)
                .collect();
            members.insert(row.id, row);
        }
        OrganizationRoster::new(ORGANIZATION, 16, members).expect("a roster")
    }

    /// City PD's period `period` resolved with no case and a roster no record names.
    fn resolve_period(
        record: &CityPdDetentionRecord,
        period: u64,
        meeting: Option<&OrganizerMeetingReceipt>,
    ) -> Result<CityPdDetentionRecord, CityPdRegisterError> {
        let roster = roster(&[]);
        let organization = OrganizationPeriodFile {
            organization_id: ORGANIZATION,
            meeting,
            roster: &roster,
            captured: &[],
        };
        with_seed(|rng| resolve(record, rng, period, &[], Some(&organization)))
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
            &StateForces::default(),
            &cases,
            &remembered,
            2,
            &BTreeSet::new(),
            2,
        )
        .expect("a turn");
        assert!(matches!(holding.decision, StateAdoptionDecision::Hold(_)));
        let pending = decide(
            &tree_fixture::config(3529),
            &StateForces::default(),
            &cases,
            &holding,
            &file(),
            &SUBJECT,
            2,
        )
        .expect("a decision");
        assert_eq!(
            pending,
            DetentionChoice::default(),
            "the root alone does not open the act"
        );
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
            &StateForces::default(),
            &closed,
            &adopting_turn(3529),
            &file(),
            &SUBJECT,
            2,
        )
        .expect("a decision");
        assert_eq!(
            pending,
            DetentionChoice::default(),
            "no open case documents the organization"
        );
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
                force: None,
            },
            drawn: 1,
            outcome_event: None,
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
    fn a_member_who_left_ranks_after_the_current_members_and_a_quiet_file_pauses_pursuit() {
        // Member 5, the best documented, has left the roster; member 3 is still on it.
        let roster = DetentionSubject {
            members: Some(BTreeSet::from([member(1), member(3)])),
            ..SUBJECT
        };
        let pending = chosen_for(&file(), &roster, 2)
            .pending
            .expect("member 3 acted and led City PD to nobody, so it detains");
        assert_eq!(
            pending
                .ranking
                .iter()
                .map(|row| (row.participant_id, row.former_member))
                .collect::<Vec<_>>(),
            [(member(3), false), (member(5), true)],
            "the current member first, though member 5 has more ties"
        );
        // The file filed every lead in period 1. Once those acts leave the window City PD only
        // watches; thirteen periods on, no one is pursued, but the file keeps everyone it named (the
        // Director's ruling of 2026-12-17).
        let last = PUBLIC_ACT_MEMORY_PERIODS;
        let quiet = chosen_for(&file(), &roster, last);
        assert_eq!(
            quiet.pending, None,
            "nobody has acted in the last three periods"
        );
        assert!(quiet.watch.is_some());
        assert_eq!(
            chosen_for(&file(), &roster, last + 1),
            DetentionChoice::default(),
            "no one has a record in thirteen periods, so pursuit pauses"
        );
        assert_eq!(file().known_members(), 3, "the file never forgets");
        // A new lead on member 5 brings them back with every tie the file holds on them.
        let mut renamed = file();
        renamed.file.push(DocumentedLead {
            lead: lead(5, LiberalActKind::ActedWithoutDecision, 7),
            organization_id: ORGANIZATION,
            acquired_period: last + 1,
        });
        renamed.file.sort_by_key(|row| row.lead);
        let pending = chosen_for(&renamed, &roster, last + 1)
            .pending
            .expect("member 5 is pursued again");
        assert_eq!(
            pending
                .ranking
                .iter()
                .map(|row| (row.participant_id, row.documented_ties, row.former_member))
                .collect::<Vec<_>>(),
            [(member(5), 3, true)],
            "member 5 again, with all three ties; member 3, still quiet, is not pursued"
        );
        assert_eq!(renamed.known_members(), 3);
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

        let resolved = resolve_period(&record, 3, None).expect("City PD's period resolves");
        assert_eq!(resolved.pending, None);
        assert_eq!(resolved.held, held);
        assert_eq!(resolved.file, record.file);
        // The member stays on the record while held, and leaves it when free.
        let mut current = resolved;
        for period in 4..3 + row.detention.periods {
            current = resolve_period(&current, period, None).expect("a later period");
            assert_eq!(current.held, held, "still held in period {period}");
        }
        let free =
            resolve_period(&current, 3 + row.detention.periods, None).expect("the release period");
        assert_eq!(free.held.len(), 0);
        // The first detention City PD began stays on the record after its member is free, for
        // the State's tree: the organization outlasted it from period 4.
        assert_eq!(
            free.first_detentions,
            BTreeMap::from([(ForceKind::CityPd, 3)])
        );
        assert!(free.detained_before(3).is_empty());
        assert_eq!(free.detained_before(4), BTreeSet::from([ForceKind::CityPd]));
        let mut again = free;
        again.first_detentions = BTreeMap::from([(ForceKind::CityPd, 1)]);
        again.pending = decided(&again);
        let later = resolve_period(&again, 3, None).expect("a second detention");
        assert_eq!(later.held.len(), 1);
        assert_eq!(
            later.first_detentions,
            BTreeMap::from([(ForceKind::CityPd, 1)]),
            "a later detention keeps the first period"
        );
    }

    #[test]
    fn the_members_held_in_a_period_are_those_still_held_and_those_decided_for_it() {
        let mut record = file();
        record.held = vec![HeldDetention {
            detention: Detention {
                participant_id: member(3),
                organization_id: ORGANIZATION,
                from_period: 1,
                periods: 2,
                supported_at: None,
                force: None,
            },
            drawn: 1,
            outcome_event: None,
        }];
        assert_eq!(
            held_in(&record, 2).expect("a reading"),
            BTreeSet::from([member(3)])
        );
        assert!(
            held_in(&record, 3).expect("a reading").is_empty(),
            "member 3 is free from period 3"
        );
        record.pending = decided(&record);
        assert_eq!(
            held_in(&record, 3).expect("a reading"),
            BTreeSet::from([member(5)]),
            "the member City PD decided to detain in period 3 is held in it"
        );
    }

    fn meeting(
        period: u64,
        leads: Vec<DocumentableLead>,
        detentions: Vec<OrganizerDetentionAnswerRow>,
    ) -> OrganizerMeetingReceipt {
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
            leads,
            split_pressures: vec![],
            membership: vec![],
            invitations: vec![],
            assigned_work: vec![],
            acts: vec![],
            detentions,
            member_contacts: vec![],
            learners: vec![],
            full_time: vec![],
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
        let next = resolve_period(&record, 2, Some(&receipt)).expect("City PD's period resolves");
        assert_eq!(
            next.file.len(),
            2,
            "a lead already filed is not filed twice"
        );
        assert_eq!(next.file[1].lead, receipt.leads[1]);
        assert_eq!(next.file[1].acquired_period, 2);
        assert_eq!(next.file[1].organization_id, ORGANIZATION);
        assert_eq!(next.known_members(), 2);
        let unmet = resolve_period(&record, 2, None).expect("a period with no meeting");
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
            force: None,
        };
        let mut record = file();
        record.held = vec![HeldDetention {
            detention: unsupported,
            drawn: 2,
            outcome_event: None,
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
        let next = resolve_period(&record, 4, Some(&absorbed)).expect("an absorbed detention");
        assert_eq!(next.held[0].detention, unsupported);

        let paid = answer(
            DetentionAnswer::PaySupport,
            OrganizerDetentionAnswerBasis::Ordered,
        );
        let next = resolve_period(&record, 4, Some(&paid)).expect("a supported detention");
        assert_eq!(next.held[0].detention.supported_at, Some(4));
        assert_eq!(next.held[0].detention.release_period(), Ok(5));
        let after =
            resolve_period(&next, 5, None).expect("the period it would still have been held in");
        assert!(
            after.held.is_empty(),
            "free in period 5 rather than period 6"
        );

        record.held.clear();
        assert_eq!(
            resolve_period(&record, 4, Some(&paid)),
            Err(CityPdRegisterError::History),
            "support names a detention City PD holds"
        );
    }

    /// A case City PD opened in `acquired_period` from the public record `record`.
    fn captured(record: [u8; 32], acquired_period: u64) -> CityPdCase {
        CityPdCase {
            case_id: record,
            source_id: record,
            source_kind: CityPdCaseSource::ObservedOrganizerReceipt,
            observed_period: acquired_period,
            acquired_period,
            ..tree_fixture::open_cases(1).remove(0)
        }
    }

    #[test]
    fn a_record_city_pd_captured_documents_each_member_the_roster_shows_it_to_name() {
        let record = filed(&[]);
        let supporter = |tail| OrganizationMemberId::derive(ORGANIZATION, [tail; 32]);
        // Record 7 names member 5; record 8 names member 3, and City PD never captured it;
        // record 9 it captured, and no member is named by it.
        let named = roster(&[(5, [7; 32]), (3, [8; 32])]);
        let cases = [captured([7; 32], 2), captured([9; 32], 2)];
        let organization = OrganizationPeriodFile {
            organization_id: ORGANIZATION,
            meeting: None,
            roster: &named,
            captured: &[],
        };
        let second = with_seed(|rng| resolve(&record, rng, 2, &cases, Some(&organization)))
            .expect("City PD's period resolves");
        assert_eq!(
            second.records,
            vec![DocumentedRecord {
                member: supporter(5),
                record: [7; 32],
                organization_id: ORGANIZATION,
                acquired_period: 2,
            }],
            "only a record City PD holds and the roster shows to name a member documents them"
        );
        assert_eq!(second.known_members(), 1);
        babylon_practice_contract::validate_city_pd_detention_record(&second)
            .expect("the file with a named record is a valid record");

        // City PD captures record 8 a period later; the row it already has keeps its period.
        let cases = [cases[0].clone(), captured([8; 32], 3), cases[1].clone()];
        let third = with_seed(|rng| resolve(&second, rng, 3, &cases, Some(&organization)))
            .expect("City PD's period resolves");
        let mut expected = vec![
            DocumentedRecord {
                member: supporter(3),
                record: [8; 32],
                organization_id: ORGANIZATION,
                acquired_period: 3,
            },
            second.records[0],
        ];
        expected.sort_by_key(|row| (row.member, row.record));
        assert_eq!(third.records, expected);
        let again = with_seed(|rng| resolve(&third, rng, 4, &cases, Some(&organization)))
            .expect("City PD's period resolves");
        assert_eq!(again.records, third.records, "a record is filed once");
        let alone = with_seed(|rng| resolve(&record, rng, 2, &cases, None))
            .expect("a campaign with no organization");
        assert_eq!(alone.records.len(), 0);
    }

    /// A case City PD opened in `acquired_period` when a paid visit read the public record
    /// `record`, which the venue published of the organizer receipt `receipt`.
    fn published(record: [u8; 32], receipt: [u8; 32], acquired_period: u64) -> CityPdCase {
        CityPdCase {
            source_receipt_id: Some(receipt),
            case_source_witness_id: Some([0xee; 32]),
            ..captured(record, acquired_period)
        }
    }

    #[test]
    fn a_published_receipt_documents_each_member_it_names_once_and_never_ranks_the_organizer() {
        let record = filed(&[]);
        let supporter = |tail| OrganizationMemberId::derive(ORGANIZATION, [tail; 32]);
        // The venue published receipt 0x21 as record 7 and receipt 0x22 as record 8. Receipt
        // 0x21 names the organizer and member 3; record 7 names member 3 as well, and member 5.
        // Receipt 0x22, an agitation, names the organizer alone. Receipt 0x23 names member 5,
        // and the venue never published it.
        let named = roster(&[
            (1, [0x21; 32]),
            (1, [0x22; 32]),
            (3, [0x21; 32]),
            (3, [7; 32]),
            (5, [7; 32]),
            (5, [0x23; 32]),
        ]);
        let cases = [
            published([7; 32], [0x21; 32], 2),
            published([8; 32], [0x22; 32], 2),
        ];
        let organization = OrganizationPeriodFile {
            organization_id: ORGANIZATION,
            meeting: None,
            roster: &named,
            captured: &[],
        };
        let second = with_seed(|rng| resolve(&record, rng, 2, &cases, Some(&organization)))
            .expect("City PD's period resolves");
        let row = |tail, record| DocumentedRecord {
            member: supporter(tail),
            record,
            organization_id: ORGANIZATION,
            acquired_period: 2,
        };
        let mut expected = vec![
            row(1, [7; 32]),
            row(1, [8; 32]),
            row(3, [7; 32]),
            row(5, [7; 32]),
        ];
        expected.sort_by_key(|row| (row.member, row.record));
        assert_eq!(
            second.records, expected,
            "each published record is filed once under each member it or its receipt names"
        );
        babylon_practice_contract::validate_city_pd_detention_record(&second)
            .expect("the file is a valid record");

        // Member 3 is named by the record and by its receipt, and is counted once, in the
        // ranking and in the watch yield alike. The organizer is in the file and never ranked.
        let organizer = named.organizer().id.to_bytes();
        let documented = babylon_practice_contract::documented_participants(
            &second.file,
            &second.records,
            Some(organizer),
            None,
            2,
        )
        .expect("the file's members");
        let ranked: Vec<_> = documented
            .iter()
            .filter(|row| row.participant_id != organizer)
            .map(|row| {
                (
                    row.participant_id,
                    row.public_activities,
                    row.recent_records,
                )
            })
            .collect();
        let mut counted = vec![
            (supporter(3).to_bytes(), 1, 1),
            (supporter(5).to_bytes(), 1, 1),
        ];
        counted.sort_unstable();
        assert_eq!(ranked, counted);
        let subject = DetentionSubject {
            organizer_member: organizer,
            ..SUBJECT
        };
        let choice = chosen_for(&second, &subject, 2);
        let watch = choice
            .watch
            .expect("the records are fresh, so City PD watches");
        assert_eq!(
            watch
                .ranking
                .iter()
                .map(|row| (row.participant_id, row.documented_ties, row.recent_records))
                .collect::<Vec<_>>(),
            counted,
            "the organizer's two records put no one else ahead and never rank the organizer"
        );

        // A receipt in a case that no paid visit read from the venue documents no one: such
        // a case is not of a published receipt.
        let unread = [CityPdCase {
            case_source_witness_id: None,
            ..published([9; 32], [0x23; 32], 2)
        }];
        let unpublished = with_seed(|rng| resolve(&record, rng, 2, &unread, Some(&organization)))
            .expect("City PD's period resolves");
        assert_eq!(unpublished.records.len(), 0);
        let again = with_seed(|rng| resolve(&second, rng, 3, &cases, Some(&organization)))
            .expect("City PD's period resolves");
        assert_eq!(again.records, second.records, "a record is filed once");
    }

    /// ADR361 R1.1: watching member 5 leads City PD to member 7 in period 2, and member 5's third act in the
    /// window outruns that.
    #[test]
    fn city_pd_watches_a_member_who_leads_it_to_people_and_detains_once_their_acts_outrun_that() {
        let named = |tail, record, acquired_period| DocumentedRecord {
            member: OrganizationMemberId::from_bytes(member(tail)),
            record: [record; 32],
            organization_id: ORGANIZATION,
            acquired_period,
        };
        let sides = |ranking: &[RankedParticipant]| {
            ranking
                .iter()
                .map(|row| (row.participant_id, row.new_ties, row.new_acts))
                .collect::<Vec<_>>()
        };
        let mut record = CityPdDetentionRecord {
            records: vec![named(5, 7, 2), named(7, 7, 2)],
            ..filed(&[])
        };
        let choice = chosen(&record, 2);
        assert_eq!(choice.pending, None, "one new person for one act");
        let watch = choice.watch.expect("City PD keeps the watch on its record");
        assert_eq!(watch.period, 2);
        assert_eq!(
            sides(&watch.ranking),
            [(member(5), 1, 1), (member(7), 1, 1)],
            "the watch keeps each member's two counts for the full view"
        );
        record.watch = Some(watch);
        babylon_practice_contract::validate_city_pd_detention_record(&record)
            .expect("the watch is one the record's own file makes");
        // Resolving the next period clears the watch until City PD chooses again.
        let next = resolve_period(&record, 3, None).expect("City PD's period resolves");
        assert_eq!(next.watch, None);

        record.watch = None;
        record.records = vec![named(5, 7, 2), named(5, 8, 3), named(7, 7, 2)];
        let choice = chosen(&record, 3);
        assert_eq!(choice.watch, None);
        let pending = choice.pending.expect("a second act and nobody new");
        let CityPdDecision::Detain(intent) = &pending.decision.decision else {
            panic!("a detention decision");
        };
        assert_eq!(
            (intent.target_member_id, intent.source_period),
            (member(5), 3)
        );
        assert_eq!(
            sides(&pending.ranking),
            [(member(5), 1, 2), (member(7), 1, 1)]
        );
        // With somebody new beside member 5 in the same act, City PD is back on watch.
        record.records = vec![
            named(5, 7, 2),
            named(5, 8, 3),
            named(7, 7, 2),
            named(9, 8, 3),
        ];
        assert_eq!(chosen(&record, 3).pending, None);
        // Once nobody has acted for the whole window, it still watches.
        assert_eq!(chosen(&record, 3 + DETENTION_WATCH_PERIODS).pending, None);
    }

    /// ADR422: the best documented member still leads City PD to people, so it detains another. The cells hold the
    /// member the decision names, and the period's record finds them there; a game stopped where they did not.
    #[test]
    fn the_detention_that_begins_holds_the_member_city_pd_chose_and_not_the_best_documented() {
        let named = |tail, record| DocumentedRecord {
            member: OrganizationMemberId::from_bytes(member(tail)),
            record: [record; 32],
            organization_id: ORGANIZATION,
            acquired_period: 2,
        };
        let mut record = CityPdDetentionRecord {
            records: vec![named(5, 7), named(5, 8), named(7, 7), named(9, 7)],
            ..filed(&[lead(3, LiberalActKind::ActedWithoutDecision, 4)])
        };
        for row in &mut record.file {
            row.acquired_period = 2;
        }
        let pending = chosen(&record, 2)
            .pending
            .expect("member 3 led it to nobody");
        assert_eq!(pending.ranking[0].participant_id, member(5));
        assert_eq!(pending.target(), Some(member(3)));
        record.pending = Some(pending);

        let forecast = with_seed(|rng| in_force(&record, rng, 3)).expect("the forecast reads");
        let next = resolve_period(&record, 3, None).expect("City PD's period resolves");
        for held in [&forecast, &next.held] {
            assert_eq!(
                held.iter()
                    .map(|row| (row.detention.participant_id, row.detention.from_period))
                    .collect::<Vec<_>>(),
                [(member(3), 3)]
            );
        }
        assert_eq!(
            held_in(&record, 3).expect("the decision reads"),
            BTreeSet::from([member(3)]),
            "read before the draw, it is the same member"
        );
    }

    /// The tree after the State adopted nodes 2 to 6, one each period, and the turn of period 6
    /// that holds them all, with the state and federal forces carried.
    fn three_force_turn(forces: &StateForces) -> StateTreeTurn {
        let pd = tree_fixture::config(3529);
        let mut record = tree_fixture::opening();
        for period in 1..=5 {
            record = state_tree_turn::state_tree_turn(
                &pd,
                forces,
                &tree_fixture::open_cases(period),
                &record,
                0,
                &tree_fixture::below_detained(),
                u64::from(period),
            )
            .expect("a turn")
            .record;
        }
        let turn = state_tree_turn::state_tree_turn(
            &pd,
            forces,
            &tree_fixture::open_cases(5),
            &record,
            0,
            &tree_fixture::below_detained(),
            6,
        )
        .expect("a turn");
        for kind in DETENTION_WEIGHING_ORDER {
            assert!(opens(&turn.record, kind), "the tree opens {kind:?}'s act");
        }
        turn
    }

    /// Four members besides the organizer, best documented first: 5, 3, 7 and 9. Each acted in public in period
    /// 4 and led City PD to nobody.
    fn four_members() -> CityPdDetentionRecord {
        let acted = |tail, evidence| lead(tail, LiberalActKind::ActedWithoutDecision, evidence);
        let mut record = filed(&[
            lead(1, LiberalActKind::LooseTalk, 1),
            acted(3, 2),
            acted(3, 3),
            acted(5, 4),
            acted(5, 5),
            acted(5, 6),
            acted(7, 7),
            acted(9, 8),
        ]);
        for row in &mut record.file {
            row.acquired_period = 4;
        }
        record
    }

    fn three_force_choice(
        record: &CityPdDetentionRecord,
        forces: &StateForces,
        period: u64,
    ) -> DetentionChoice {
        decide(
            &tree_fixture::config(3529),
            forces,
            &tree_fixture::open_cases(1),
            &three_force_turn(forces),
            record,
            &SUBJECT,
            period,
        )
        .expect("a decision")
    }

    #[test]
    fn with_nodes_five_and_six_held_three_members_are_at_risk_in_one_close() {
        let forces = tree_fixture::forces(3856, 1100);
        let mut record = four_members();
        let choice = three_force_choice(&record, &forces, 5);
        let target = |pending: &PendingDetention| match &pending.decision.decision {
            CityPdDecision::Detain(intent) => (pending.decision.actor_id, intent.target_member_id),
            _ => panic!("a detention decision"),
        };
        assert_eq!(
            choice.pending.as_ref().map(target),
            Some((1, member(7))),
            "City PD takes the third-best-documented member"
        );
        assert_eq!(
            choice
                .forces
                .iter()
                .map(|row| (
                    row.force,
                    row.watch.is_some(),
                    row.pending.as_ref().map(target)
                ))
                .collect::<Vec<_>>(),
            vec![
                (ForceKind::StatePolice, false, Some((2, member(3)))),
                (ForceKind::Federal, false, Some((3, member(5)))),
            ],
            "the federal force takes the best-documented member and the state force the next, \
             each as its own actor"
        );
        let federal_price = forces
            .federal
            .and_then(|force| force.detention)
            .expect("federal terms")
            .price;
        let federal = choice.forces[1]
            .pending
            .as_ref()
            .expect("a federal decision");
        let CityPdDecision::Detain(intent) = &federal.decision.decision else {
            panic!("a detention decision");
        };
        assert_eq!(
            (intent.price_hours, intent.price_micros),
            (federal_price.hours, federal_price.money_micros),
            "each force pays its own price"
        );
        assert_eq!(
            federal.available,
            three_force_turn(&forces).remaining_of(ForceKind::Federal),
            "from what the tree's turn left of its own paid time"
        );
        record.pending = choice.pending;
        record.forces = choice.forces;
        babylon_practice_contract::validate_city_pd_detention_record(&record)
            .expect("the record keeps all three decisions");

        // The three detentions begin together in the next period, each drawn from its force's
        // own stream, and the record holds all three.
        let held = with_seed(|rng| in_force(&record, rng, 6)).expect("the detentions begin");
        assert_eq!(
            held.iter()
                .map(|row| (row.detention.participant_id, row.detention.force_kind()))
                .collect::<Vec<_>>(),
            vec![
                (member(3), ForceKind::StatePolice),
                (member(5), ForceKind::Federal),
                (member(7), ForceKind::CityPd),
            ]
        );
        let federal_held = held[1];
        assert!((1..=12).contains(&federal_held.detention.periods));
        assert_eq!(
            babylon_practice_contract::exact_length(12, federal_held.drawn),
            Some(federal_held.detention.periods)
        );
        let resolved = resolve_period(&record, 6, None).expect("the period resolves");
        assert_eq!(resolved.held, held);
        assert_eq!(resolved.forces, vec![]);
        assert_eq!(resolved.pending, None);

        // At the next close a member still held when a decision would resolve is not weighed:
        // the forces take, in order, those the draws freed by then, and member 9.
        let free: Vec<_> = held
            .iter()
            .filter(|row| !row.detention.holds(7).expect("a period"))
            .map(|row| row.detention.participant_id)
            .collect();
        let mut expected: Vec<[u8; 32]> = [member(5), member(3), member(7)]
            .into_iter()
            .filter(|id| free.contains(id))
            .collect();
        expected.push(member(9));
        let next = three_force_choice(&resolved, &forces, 6);
        let mut taken = vec![];
        for row in next.forces.iter().rev() {
            taken.push(row.pending.as_ref().map(target).expect("a decision").1);
        }
        taken.extend(next.pending.as_ref().map(|pending| target(pending).1));
        expected.truncate(3);
        assert_eq!(taken, expected);
    }

    #[test]
    fn the_federal_watch_shields_the_leader_while_any_member_yields() {
        let forces = tree_fixture::forces(3856, 1100);
        // Member 9, the least documented, shows up in a captured record of period 5.
        let mut record = four_members();
        record.records = vec![DocumentedRecord {
            member: OrganizationMemberId::from_bytes(member(9)),
            record: [7; 32],
            organization_id: ORGANIZATION,
            acquired_period: 5,
        }];
        let choice = three_force_choice(&record, &forces, 5);
        let federal = &choice.forces[1];
        assert_eq!(federal.force, ForceKind::Federal);
        let watch = federal.watch.as_ref().expect("the federal force watches");
        assert_eq!(watch.ranking[0].participant_id, member(5));
        assert_eq!(federal.pending, None);
        let state = choice.forces[0].pending.as_ref().expect("a state decision");
        assert_eq!(state.ranking[0].participant_id, member(3));
        // The record names member 9 once more, a second act that led City PD to nobody.
        assert_eq!(choice.watch, None);
        let city_pd = choice.pending.as_ref().expect("a City PD decision");
        assert_eq!(
            city_pd
                .ranking
                .iter()
                .map(|row| row.participant_id)
                .collect::<Vec<_>>(),
            vec![member(9), member(7)],
            "the leader is safe from every force while the organization stays public"
        );
        assert_eq!(city_pd.target(), Some(member(9)));
        record.pending = choice.pending.clone();
        record.forces = choice.forces;
        babylon_practice_contract::validate_city_pd_detention_record(&record)
            .expect("the watch and the decisions are ones the file makes");
    }

    #[test]
    fn a_campaign_that_does_not_carry_a_force_never_weighs_with_it() {
        let carried = tree_fixture::forces(3856, 1100);
        let turn = three_force_turn(&carried);
        let choice = decide(
            &tree_fixture::config(3529),
            &StateForces::default(),
            &tree_fixture::open_cases(1),
            &turn,
            &four_members(),
            &SUBJECT,
            5,
        )
        .expect("a decision");
        assert_eq!(choice.forces, vec![]);
        assert_eq!(
            choice
                .pending
                .as_ref()
                .map(|pending| pending.ranking[0].participant_id),
            Some(member(5)),
            "City PD weighs alone"
        );
    }

    #[test]
    fn city_pd_holds_the_members_an_engagement_lost_to_capture_but_never_the_organizer() {
        let record = file();
        let named = roster(&[]);
        let organizer = OrganizationMemberId::derive(ORGANIZATION, [1; 32]);
        let supporter = OrganizationMemberId::derive(ORGANIZATION, [3; 32]);
        let stranger = OrganizationMemberId::derive(ORGANIZATION, [9; 32]);
        let organization = OrganizationPeriodFile {
            organization_id: ORGANIZATION,
            meeting: None,
            roster: &named,
            captured: &[organizer, supporter, stranger],
        };
        let after = with_seed(|rng| resolve(&record, rng, 2, &[], Some(&organization)))
            .expect("City PD's period resolves");
        let [taken] = after.captured.as_slice() else {
            panic!("one captive: {:?}", after.captured);
        };
        assert_eq!(taken.detention.participant_id, supporter.to_bytes());
        assert_eq!(taken.detention.from_period, 3, "held from the next period");
        assert_eq!(taken.detention.force_kind(), ForceKind::CityPd);
        assert!(after.held.is_empty(), "no force decided the capture");

        // The next period reads the captive as held apart from the decided detentions.
        assert_eq!(
            captured_in_force(&after, 3).expect("in force"),
            vec![taken.detention]
        );
        with_seed(|rng| {
            assert_eq!(in_force(&after, rng, 3).expect("in force"), Vec::new());
        });

        // The dues calculation reads both sources of custody, but only during the hold.
        let free = taken.detention.release_period().expect("a release period");
        assert!(held_in(&after, 2).expect("before capture").is_empty());
        assert_eq!(
            held_in(&after, 3).expect("while captured"),
            BTreeSet::from([supporter.to_bytes()])
        );
        assert!(held_in(&after, free).expect("released").is_empty());

        // Captured again while held, the member is held once.
        let again = with_seed(|rng| resolve(&after, rng, 3, &[], Some(&organization)))
            .expect("City PD's period resolves");
        assert_eq!(again.captured, vec![*taken]);
    }

    #[test]
    fn a_captive_is_not_free_for_a_force_to_detain() {
        let mut holding = file();
        holding.captured = vec![HeldDetention {
            detention: Detention {
                participant_id: member(5),
                organization_id: ORGANIZATION,
                from_period: 3,
                periods: 2,
                supported_at: None,
                force: None,
            },
            drawn: 0,
            outcome_event: None,
        }];
        let free = free_members(&holding, &SUBJECT, 2).expect("the file reads");
        assert!(free.iter().all(|row| row.participant_id != member(5)));
        assert!(free.iter().any(|row| row.participant_id == member(3)));
    }
}
