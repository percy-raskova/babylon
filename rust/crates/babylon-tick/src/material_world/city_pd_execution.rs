//! Resolve the saved agency intent against the detached material close.

use crate::public_venue::AdmittedPublicVenueSource;
use crate::public_venue::PaidVisitPublication;
use crate::public_venue::PublicVenueAcquisition;
use crate::state_opponent::CityPdRollInput;
use babylon_graph::stable_element::StableElementResolver;
use babylon_kernel::replay::RngSeedContext;
use babylon_material_circuit::{
    AgencyAttendanceOutcome, AgencyObservationFundingReceipt, MaterialCatalog,
};
use babylon_practice_contract::{
    CityPdCase, CityPdCaseSource, CityPdCaseStatus, CityPdConfig, CityPdDecision, CityPdIntent,
    CityPdOutcome, CityPdReceipt, CityPdRecordedOdds, OrganizerEngagementRecord, PublicVenuePolicy,
};

use super::city_pd_detention::{self, DetentionSubject, OrganizationPeriodFile};
use super::city_pd_stoppage::{self, StoppageWatch};
use super::{CityPdAttempt, CityPdRegister, MaterialWorldError, PreparedMaterialWorld};

/// What the public learns of a visit that was paid for, from the period's own rows.
fn published_visit(
    candidate: &PreparedMaterialWorld,
    policy: &PublicVenuePolicy,
    config: &CityPdConfig,
    (intent, case): (&CityPdIntent, &CityPdCase),
    funding: &AgencyObservationFundingReceipt,
) -> Result<PaidVisitPublication, MaterialWorldError> {
    let published = crate::public_venue::publish_visit_of_rows(
        policy,
        config,
        intent,
        case,
        funding,
        candidate.agency_visits(),
    )
    .map_err(|_| MaterialWorldError::Wire)?;
    debug_assert_eq!(
        crate::public_venue::publish_paid_visit(
            policy,
            config,
            intent,
            case,
            funding,
            candidate.receipt_bytes(),
        )
        .as_ref(),
        Ok(&published),
        "the period's own rows say what its receipts say"
    );
    Ok(published)
}

pub(crate) fn resolve(
    candidate: &mut PreparedMaterialWorld,
    catalog: &MaterialCatalog,
    resolver: &StableElementResolver,
    opening_sources: &[AdmittedPublicVenueSource],
    rng: RngSeedContext<'_>,
    odds: Option<&CityPdRecordedOdds>,
) -> Result<(), MaterialWorldError> {
    let mut pd = candidate
        .city_pd_opening()
        .cloned()
        .ok_or(MaterialWorldError::Wire)?;
    let decision = pd
        .state
        .last_decision
        .clone()
        .ok_or(MaterialWorldError::Wire)?;
    let attendance = candidate.agency_attendance().to_vec();
    let mut venue = candidate
        .register()
        .public_venue()
        .cloned()
        .ok_or(MaterialWorldError::Wire)?;
    match &decision.decision {
        CityPdDecision::NoCases | CityPdDecision::NoFunds { .. } | CityPdDecision::Waited => {
            if !attendance.is_empty() {
                return Err(MaterialWorldError::Wire);
            }
        }
        // A detention is decided beside the visit, on the detention record, never in its place.
        CityPdDecision::Detain(_) => return Err(MaterialWorldError::Wire),
        CityPdDecision::Selected(intent) => {
            let [funding] = attendance.as_slice() else {
                return Err(MaterialWorldError::Wire);
            };
            let index = pd
                .state
                .cases
                .iter()
                .position(|case| case.case_id == intent.case_id)
                .ok_or(MaterialWorldError::Wire)?;
            let original_case = pd.state.cases[index].clone();
            if original_case.status != CityPdCaseStatus::Open
                || intent.resolve_period != candidate.register().completed_tick()
            {
                return Err(MaterialWorldError::Wire);
            }
            let mut receipt = new_receipt(&pd.config, intent, funding);
            if funding.outcome == AgencyAttendanceOutcome::Paid {
                let published = published_visit(
                    candidate,
                    &venue.policy,
                    &pd.config,
                    (intent, &original_case),
                    funding,
                )?;
                venue.records.push(published.record().clone());
                venue.records.sort_by_key(|row| (row.period, row.source_id));
                venue.validate().map_err(|_| MaterialWorldError::Wire)?;
                receipt.shift_receipt_id = Some(published.shift_evidence_id());
                receipt.payment_receipt_id = Some(published.payment_evidence_id());
                receipt.player_witness_evidence_id = crate::public_venue::read_public_visit(
                    &venue,
                    candidate
                        .register()
                        .organizer_config()
                        .ok_or(MaterialWorldError::Wire)?
                        .controlled_actor_id,
                    &published,
                )
                .map_err(|_| MaterialWorldError::Wire)?;
                let sources = crate::public_venue::read_public_venue_sources(
                    &venue,
                    pd.config.actor_id,
                    &published,
                    opening_sources,
                )
                .map_err(|_| MaterialWorldError::Wire)?;
                record_acquisitions(&mut pd, &mut receipt, sources, intent.resolve_period)?;
                // The visit closes its case only when it documented something new; otherwise the
                // case stays open and City PD returns to the venue the next period it can pay for.
                if receipt.closes_its_case() {
                    pd.state.cases[index].status = CityPdCaseStatus::Closed;
                }
                pd.state.cases.sort_by_key(|case| case.case_id);
                candidate.set_public_venue(catalog, venue, resolver)?;
            }
            let receipt = babylon_practice_contract::finalize_city_pd_receipt(receipt)
                .map_err(|_| MaterialWorldError::Wire)?;
            pd.attempts.push(CityPdAttempt {
                decision: decision.clone(),
                funding: funding.clone(),
                receipt,
            });
        }
    }
    close_period(candidate, catalog, resolver, pd, rng, odds)
}

/// The rest of City PD's period once its visit resolved: the detentions that begin in it, the
/// case a stoppage opens, the outcome each detention files, and the decisions for the next
/// period, which the State's tree turn and every force that weighs make from the file as the
/// period left it. The next visit rolls on recorded odds when the host recorded some.
fn close_period(
    candidate: &mut PreparedMaterialWorld,
    catalog: &MaterialCatalog,
    resolver: &StableElementResolver,
    mut pd: CityPdRegister,
    rng: RngSeedContext<'_>,
    odds: Option<&CityPdRecordedOdds>,
) -> Result<(), MaterialWorldError> {
    let period = candidate.register().completed_tick();
    let subject = detention_subject(candidate);
    resolve_detentions(candidate, &mut pd, rng, period, subject.as_ref())?;
    open_stoppage_case(candidate, &mut pd, period, subject.as_ref())?;
    file_detention_outcome(candidate, &mut pd, period)?;
    let roll = visit_roll(odds, rng, &pd.config, period)?;
    let forces = *candidate.forces();
    // Engagements this period used the opening share. The tree now sees this
    // close's hours and the next period opens with the same reading.
    pd.office_hours = candidate.city_pd_office_hours;
    pd.decide_next(
        catalog,
        candidate.register().state(),
        period,
        resolver,
        &super::city_pd::CityPdPeriodInputs {
            subject: subject.as_ref(),
            forces: &forces,
            roll,
        },
    )?;
    candidate.set_city_pd(catalog, pd, resolver)
}

/// Recorded odds (Amendment AN) roll on the period's one keyed draw; without them the rotation
/// decides, as before.
fn visit_roll<'a>(
    odds: Option<&'a CityPdRecordedOdds>,
    rng: RngSeedContext<'_>,
    config: &CityPdConfig,
    period: u64,
) -> Result<Option<CityPdRollInput<'a>>, MaterialWorldError> {
    let Some(odds) = odds else {
        return Ok(None);
    };
    let draw = crate::state_opponent::city_pd_visit_draw(rng, config, period)
        .map_err(|_| MaterialWorldError::Wire)?;
    Ok(Some(CityPdRollInput { odds, draw }))
}

/// The organization a detention may fall on, when the campaign has one.
fn detention_subject(candidate: &PreparedMaterialWorld) -> Option<DetentionSubject> {
    let register = candidate.register();
    DetentionSubject::of(register.organizer_config()?, register.organizer_state()?)
}

/// Resolve City PD's detention record at `period`: begin what it decided, apply the support the
/// organization's meeting paid, file the leads the meeting's slid acts left, and file each
/// public record it holds as a case under the members the roster shows it to name.
fn resolve_detentions(
    candidate: &PreparedMaterialWorld,
    pd: &mut CityPdRegister,
    rng: RngSeedContext<'_>,
    period: u64,
    subject: Option<&DetentionSubject>,
) -> Result<(), MaterialWorldError> {
    let Some(record) = &pd.detention else {
        return Ok(());
    };
    // The organization met earlier in this period; its receipt carries the support it paid and
    // the leads its slid acts left, and its roster the records that name each member.
    let register = candidate.register();
    let entry = register
        .organizer_journal()
        .and_then(|journal| journal.periods.iter().find(|entry| entry.period == period));
    let meeting = entry.and_then(|entry| entry.meeting.as_ref());
    // The members the organization's engagement of the period lost to capture (Contact).
    let captured = entry
        .and_then(|entry| entry.engagement.as_ref())
        .map(OrganizerEngagementRecord::captured_members)
        .unwrap_or_default();
    let roster = register
        .organizer_state()
        .and_then(|state| state.organization.as_ref())
        .map(|book| &book.roster);
    let organization = subject
        .zip(roster)
        .map(|(subject, roster)| OrganizationPeriodFile {
            organization_id: subject.organization_id,
            meeting,
            roster,
            captured: &captured,
        });
    pd.detention = Some(city_pd_detention::resolve(
        record,
        rng,
        period,
        &pd.state.cases,
        organization.as_ref(),
    )?);
    Ok(())
}

/// Open City PD's case from the call standing at the organization's workplace, where the State
/// held watch-the-workplace as the period opened and City PD's file, with the records this
/// period filed, links the workplace to the organization (ADR344 R3).
fn open_stoppage_case(
    candidate: &PreparedMaterialWorld,
    pd: &mut CityPdRegister,
    period: u64,
    subject: Option<&DetentionSubject>,
) -> Result<(), MaterialWorldError> {
    let register = candidate.register();
    let stoppage = register
        .organizer_config()
        .zip(register.organizer_state())
        .and_then(|(config, state)| city_pd_stoppage::observed_stoppage(config, state));
    let watch = StoppageWatch {
        campaign_id: pd.config.campaign_id,
        tree: pd.state_tree.as_ref(),
        detention: pd.detention.as_ref(),
        subject,
        stoppage,
    };
    city_pd_stoppage::open_case(&mut pd.state.cases, &watch, period)?;
    Ok(())
}

/// Keep, on each detention that began in `period`, the identity of the outcome event the
/// period's record files for it, so that the organization's support act can cite it later.
fn file_detention_outcome(
    candidate: &PreparedMaterialWorld,
    pd: &mut CityPdRegister,
    period: u64,
) -> Result<(), MaterialWorldError> {
    let before = candidate
        .city_pd_opening()
        .ok_or(MaterialWorldError::Wire)?;
    let outcomes = crate::city_pd_period_events::detention_outcome_events(
        before,
        pd,
        candidate.register().organizer_journal(),
        candidate.register().organizer_config(),
        period,
    )
    .map_err(|_| MaterialWorldError::Wire)?;
    let mut began: Vec<_> = pd
        .detention
        .iter_mut()
        .flat_map(|record| &mut record.held)
        .filter(|row| row.detention.from_period == period)
        .collect();
    if began.len() != outcomes.len() {
        return Err(MaterialWorldError::Wire);
    }
    for (member, outcome) in outcomes {
        let row = began
            .iter_mut()
            .find(|row| row.detention.participant_id == member)
            .ok_or(MaterialWorldError::Wire)?;
        row.outcome_event = Some(outcome);
    }
    Ok(())
}

fn new_receipt(
    config: &CityPdConfig,
    intent: &CityPdIntent,
    funding: &AgencyObservationFundingReceipt,
) -> CityPdReceipt {
    CityPdReceipt {
        receipt_id: [0; 32],
        campaign_id: config.campaign_id,
        actor_id: config.actor_id,
        case_id: intent.case_id,
        intent_id: intent.intent_id,
        resolve_period: intent.resolve_period,
        outcome: match funding.outcome {
            AgencyAttendanceOutcome::Paid => CityPdOutcome::Completed,
            AgencyAttendanceOutcome::NoFunds => CityPdOutcome::InsufficientFunds,
            AgencyAttendanceOutcome::InsufficientTime => CityPdOutcome::InsufficientTime,
        },
        attendance_hours: funding.attended_hours,
        wage_micros: funding.paid.micro_units(),
        shift_receipt_id: None,
        payment_receipt_id: None,
        acquired_public_fact_ids: Vec::new(),
        case_source_evidence_id: None,
        player_witness_evidence_id: None,
    }
}

fn record_acquisitions(
    pd: &mut CityPdRegister,
    receipt: &mut CityPdReceipt,
    sources: Vec<PublicVenueAcquisition>,
    period: u64,
) -> Result<(), MaterialWorldError> {
    let mut acquired = Vec::new();
    for source in sources {
        if pd
            .state
            .cases
            .iter()
            .any(|case| case.source_id == source.record.source_id)
        {
            continue;
        }
        // The venue publishes the organizer's completed contact, its held agitation and its
        // called strike, and each is a case on the organization under the receipt it names.
        let Some(organizer_receipt_id) = source.record.kind.organizer_receipt_id() else {
            return Err(MaterialWorldError::Wire);
        };
        let mut case = CityPdCase {
            case_id: [0; 32],
            actor_id: pd.config.actor_id,
            subject_id: source.record.workplace_id,
            county: pd.config.county,
            public_venue_id: source.record.venue_id,
            source_id: source.record.source_id,
            source_kind: CityPdCaseSource::ObservedOrganizerReceipt,
            source_receipt_id: Some(organizer_receipt_id),
            case_source_witness_id: Some(source.witness_id),
            observed_period: source.record.period,
            acquired_period: period,
            status: CityPdCaseStatus::Open,
        };
        case.case_id = babylon_practice_contract::city_pd_case_id(&case)
            .map_err(|_| MaterialWorldError::Wire)?;
        acquired.push((case.source_id, source.witness_id));
        pd.state.cases.push(case);
    }
    acquired.sort_unstable();
    if acquired.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
        return Err(MaterialWorldError::Wire);
    }
    if !acquired.is_empty() {
        receipt
            .acquired_public_fact_ids
            .extend(acquired.iter().map(|(source, _)| *source));
        receipt.case_source_evidence_id = super::city_pd::acquired_evidence(&acquired)?;
    }
    Ok(())
}
