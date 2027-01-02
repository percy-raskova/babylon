//! Period-specific organizer knowledge, inserted before the material tick marker.

use crate::archive_revision::{ArchiveDossierRead, ArchiveDossierState, ArchiveReadScope};
use crate::economic_content::{EconomicAdmissionOwner, EconomicContentHandle};
use crate::identity::CampaignId;
use crate::material_runtime::MaterialRuntimeError;
use crate::organizer_runtime::CityPdEncounter;
use crate::organizer_runtime::OrganizerFoodDelivery;
use crate::{
    ArchiveCitation, ArchiveDirtyBatch, ArchiveDossierProducer, ArchiveKnowledge, ArchiveLink,
    ArchivePageInput, ArchivePageRef, ArchiveProducerOutcome, ArchiveSignal, ArchiveSubject,
    ArchiveSubjectKind, PendingArchiveReceipt, SemanticArchiveError,
};
use babylon_practice_contract::OrganizerPeriodJournalEntries;
use babylon_practice_contract::{CountyReviewConfig, SessionRecord};
use babylon_practice_contract::{OrganizerAidCashStatus, OrganizerPeriodJournal};

use crate::archive;
use crate::material_runtime::ArchiveFoundationCandidate;
use crate::material_runtime::CapturedArchiveOrganizerRegister;
use crate::production_projection::diagnostics::Stage;
use crate::production_projection::diagnostics::Timing;
use crate::CampaignFoundation;
use babylon_practice_contract::OrganizerCollectionResolution;
use babylon_practice_contract::{
    OrganizerAidMaterialPostings, OrganizerAidResolutionReceipt, OrganizerChoice,
    OrganizerCollectionOutcome, OrganizerConfig, OrganizerHearingReceipt, OrganizerHearingReview,
    OrganizerInquiry, OrganizerObservation, OrganizerOutcome, OrganizerPartnerResponse,
    OrganizerReceipt, OrganizerReport,
};
use babylon_tick::material_world::MaterialWorldRegister;
use postgres::Config;
use postgres::IsolationLevel;
use postgres::Row;
use postgres::{GenericClient, NoTls};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::{Mutex, PoisonError};
use uuid::Uuid;

fn hex(bytes: &[u8; 32]) -> String {
    crate::michigan_economy::digest_hex(bytes)
}
fn citation(
    actor: u64,
    observed: u64,
    acquired: u64,
    id: &[u8; 32],
) -> Result<ArchiveCitation, SemanticArchiveError> {
    receipt_citation(actor, observed, acquired, &hex(id))
}

fn receipt_citation(
    actor: u64,
    observed: u64,
    acquired: u64,
    id: &str,
) -> Result<ArchiveCitation, SemanticArchiveError> {
    ArchiveCitation::try_new(
        "committed-organizer-report-v1".into(),
        format!(
            "source-actor/{actor}/observed-period/{observed}/acquired-period/{acquired}/receipt/{id}"
        ),
    )
}
fn observation_citation(
    observation: &OrganizerObservation,
) -> Result<ArchiveCitation, SemanticArchiveError> {
    ArchiveCitation::try_new(
        match &observation.report {
            OrganizerReport::Partner { .. } => "derived-scoped-partner-report-v1",
            _ => "committed-organizer-report-v1",
        }.into(),
        format!(
            "source-actor/{}/observed-period/{}/acquired-period/{}/observation/{}/action-receipt/{}",
            observation.source_actor_id,
            observation.observed_period,
            observation.acquired_period,
            hex(&observation.observation_id),
            observation
                .receipt_id
                .as_ref()
                .map_or_else(|| "automatic-report".into(), hex),
        ),
    )
}

fn archive_error(_: SemanticArchiveError) -> MaterialRuntimeError {
    MaterialRuntimeError::OrganizerStorage
}

fn validate_observation_columns(
    expected: &OrganizerObservation,
    observation_id: &[u8],
    actor_id: &str,
    subject_id: &str,
    periods: (i64, i64),
    bytes: &[u8],
) -> Result<(), MaterialRuntimeError> {
    if observation_id != expected.observation_id
        || actor_id != expected.actor_id.to_string()
        || subject_id != expected.subject_id.to_string()
        || u64::try_from(periods.0).ok() != Some(expected.observed_period)
        || u64::try_from(periods.1).ok() != Some(expected.acquired_period)
        || bytes
            != serde_json::to_vec(expected).map_err(|_| MaterialRuntimeError::OrganizerStorage)?
    {
        return Err(MaterialRuntimeError::OrganizerStorage);
    }
    Ok(())
}

fn validate_observation_row(
    row: &Row,
    expected: &OrganizerObservation,
) -> Result<(), MaterialRuntimeError> {
    validate_observation_columns(
        expected,
        &row.get::<_, Vec<u8>>("observation_id"),
        &row.get::<_, String>("actor_id"),
        &row.get::<_, String>("subject_id"),
        (row.get("observed_period"), row.get("acquired_period")),
        &row.get::<_, Vec<u8>>("observation_bytes"),
    )
}

fn validate_receipt_columns(
    expected: &OrganizerReceipt,
    receipt_id: &[u8],
    actor_id: &str,
    resolve_tick: i64,
    bytes: &[u8],
) -> Result<(), MaterialRuntimeError> {
    if receipt_id != expected.receipt_id
        || actor_id != expected.actor_id.to_string()
        || u64::try_from(resolve_tick).ok() != Some(expected.period)
        || bytes
            != serde_json::to_vec(expected).map_err(|_| MaterialRuntimeError::OrganizerStorage)?
    {
        return Err(MaterialRuntimeError::OrganizerStorage);
    }
    Ok(())
}

fn validate_receipt_row(
    row: &Row,
    expected: &OrganizerReceipt,
) -> Result<(), MaterialRuntimeError> {
    validate_receipt_columns(
        expected,
        &row.get::<_, Vec<u8>>("receipt_id"),
        &row.get::<_, String>("actor_id"),
        row.get("resolve_tick"),
        &row.get::<_, Vec<u8>>("receipt_bytes"),
    )
}

fn report_subject_kind(observation: &OrganizerObservation) -> ArchiveSubjectKind {
    match &observation.report {
        OrganizerReport::Partner { .. } => ArchiveSubjectKind::Organization,
        _ => ArchiveSubjectKind::Workplace,
    }
}

fn report_rows<'a>(
    config: &'a OrganizerConfig,
    journal: &'a OrganizerPeriodJournal,
) -> impl Iterator<Item = &'a OrganizerObservation> {
    config.initial_observations.iter().chain(
        journal
            .periods
            .iter()
            .flat_map(|entries| &entries.observations),
    )
}

pub(crate) fn insert_projection(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    register: &MaterialWorldRegister,
) -> Result<(), MaterialRuntimeError> {
    let Some(config) = register.organizer_config() else {
        return Ok(());
    };
    let state = register
        .organizer_state()
        .ok_or(MaterialRuntimeError::OrganizerStorage)?;
    let journal = register
        .organizer_journal()
        .ok_or(MaterialRuntimeError::OrganizerStorage)?;
    if state.period != 0 {
        validate_subjects(client, campaign, config)?;
    }
    let actor = config.controlled_actor_id.to_string();
    insert_subjects(client, campaign, config)?;
    for observation in report_rows(config, journal) {
        if observation.actor_id != config.controlled_actor_id {
            continue;
        }
        let bytes =
            serde_json::to_vec(observation).map_err(|_| MaterialRuntimeError::OrganizerStorage)?;
        let observed =
            i64::try_from(observation.observed_period).map_err(|_| MaterialRuntimeError::Bounds)?;
        let acquired =
            i64::try_from(observation.acquired_period).map_err(|_| MaterialRuntimeError::Bounds)?;
        let count = client.execute("INSERT INTO babylon_state.organizer_observation_v1 (campaign_id,observation_id,actor_id,subject_id,observed_period,acquired_period,observation_bytes) VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT DO NOTHING", &[campaign.as_uuid(),&&observation.observation_id[..],&actor,&observation.subject_id.to_string(),&observed,&acquired,&bytes])?;
        if count == 0 {
            let stored = client.query_one("SELECT observation_id,actor_id,subject_id,observed_period,acquired_period,observation_bytes FROM babylon_state.organizer_observation_v1 WHERE campaign_id=$1 AND observation_id=$2", &[campaign.as_uuid(),&&observation.observation_id[..]])?;
            validate_observation_row(&stored, observation)?;
        }
        let citation = observation_citation(observation).map_err(archive_error)?;
        archive::insert_grant_row(
            client,
            campaign,
            report_subject_kind(observation).as_str(),
            &observation.subject_id.to_string(),
            &format!("report-{}", hex(&observation.observation_id)),
            observation.acquired_period,
            &citation,
        )
        .map_err(archive_error)?;
    }
    let organizer_receipts = journal
        .periods
        .iter()
        .flat_map(OrganizerPeriodJournalEntries::receipts);
    for receipt in organizer_receipts {
        if receipt.actor_id != config.controlled_actor_id {
            continue;
        }
        let bytes =
            serde_json::to_vec(receipt).map_err(|_| MaterialRuntimeError::OrganizerStorage)?;
        let tick = i64::try_from(receipt.period).map_err(|_| MaterialRuntimeError::Bounds)?;
        let count = client.execute("INSERT INTO babylon_state.organizer_receipt_v1 (campaign_id,receipt_id,actor_id,resolve_tick,receipt_bytes) VALUES ($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING", &[campaign.as_uuid(),&&receipt.receipt_id[..],&actor,&tick,&bytes])?;
        if count == 0 {
            let stored = client.query_one("SELECT receipt_id,actor_id,resolve_tick,receipt_bytes FROM babylon_state.organizer_receipt_v1 WHERE campaign_id=$1 AND receipt_id=$2", &[campaign.as_uuid(),&&receipt.receipt_id[..]])?;
            validate_receipt_row(&stored, receipt)?;
        }
        let citation = citation(
            receipt.actor_id,
            receipt.period,
            receipt.period,
            &receipt.receipt_id,
        )
        .map_err(archive_error)?;
        archive::insert_grant_row(
            client,
            campaign,
            "organization",
            &actor,
            &format!("practice-{}", hex(&receipt.receipt_id)),
            receipt.period,
            &citation,
        )
        .map_err(archive_error)?;
    }
    for evidence in hearing_evidence(journal, state.period) {
        archive::insert_grant_row(
            client,
            campaign,
            "organization",
            &actor,
            &evidence.key(),
            evidence.period(),
            &evidence
                .citation(config.controlled_actor_id)
                .map_err(archive_error)?,
        )
        .map_err(archive_error)?;
    }
    insert_county_session_grant(
        client,
        campaign,
        register,
        config.controlled_actor_id,
        state.period,
    )?;
    insert_encounters(client, campaign, register)?;
    validate_projection(client, campaign, register)
}

/// Grants the organization's page the county review session held in `period`, if there is one.
fn insert_county_session_grant(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    register: &MaterialWorldRegister,
    actor: u64,
    period: u64,
) -> Result<(), MaterialRuntimeError> {
    let Some(session) = register
        .county_review()
        .and_then(|county| county.state().last_session.as_ref())
        .filter(|session| session.period == period)
    else {
        return Ok(());
    };
    archive::insert_grant_row(
        client,
        campaign,
        "organization",
        &actor.to_string(),
        &county_session_key(session),
        session.period,
        &county_session_citation(actor, session).map_err(archive_error)?,
    )
    .map_err(archive_error)
}

fn encounter_key(value: &CityPdEncounter) -> String {
    format!("city-pd-{}", hex(&value.receipt_id))
}

fn encounter_citation(value: &CityPdEncounter) -> Result<ArchiveCitation, SemanticArchiveError> {
    ArchiveCitation::try_new(
        "committed-public-venue-check-in-v1".into(),
        format!(
            "actor/{}/workplace/{}/period/{}/source/{}/receipt/{}",
            value.controlled_actor_id,
            value.subject_id,
            value.resolve_period,
            hex(&value.venue_source_id),
            hex(&value.receipt_id)
        ),
    )
}

fn insert_encounters(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    register: &MaterialWorldRegister,
) -> Result<(), MaterialRuntimeError> {
    for value in crate::organizer_runtime::encounter::projections(register)? {
        let bytes = crate::organizer_runtime::encounter::canonical_bytes(&value)?;
        let actor = value.controlled_actor_id.to_string();
        let subject = value.subject_id.to_string();
        let tick = i64::try_from(value.resolve_period).map_err(|_| MaterialRuntimeError::Bounds)?;
        let count = client.execute("INSERT INTO babylon_state.organizer_encounter_v1 (campaign_id,receipt_id,actor_id,subject_id,resolve_tick,encounter_bytes) VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING", &[campaign.as_uuid(), &&value.receipt_id[..], &actor, &subject, &tick, &bytes])?;
        if count == 0 {
            let row = client.query_one("SELECT receipt_id,actor_id,subject_id,resolve_tick,encounter_bytes FROM babylon_state.organizer_encounter_v1 WHERE campaign_id=$1 AND receipt_id=$2", &[campaign.as_uuid(), &&value.receipt_id[..]])?;
            validate_encounter_row(&row, &value)?;
        }
        archive::insert_grant_row(
            client,
            campaign,
            "workplace",
            &subject,
            &encounter_key(&value),
            value.resolve_period,
            &encounter_citation(&value).map_err(archive_error)?,
        )
        .map_err(archive_error)?;
    }
    Ok(())
}

fn validate_encounter_row(row: &Row, value: &CityPdEncounter) -> Result<(), MaterialRuntimeError> {
    if row.get::<_, Vec<u8>>("receipt_id") != value.receipt_id
        || row.get::<_, String>("actor_id") != value.controlled_actor_id.to_string()
        || row.get::<_, String>("subject_id") != value.subject_id.to_string()
        || u64::try_from(row.get::<_, i64>("resolve_tick")).ok() != Some(value.resolve_period)
        || row.get::<_, Vec<u8>>("encounter_bytes")
            != crate::organizer_runtime::encounter::canonical_bytes(value)?
    {
        return Err(MaterialRuntimeError::OrganizerStorage);
    }
    Ok(())
}

fn validate_encounter_grant(
    row: &Row,
    value: &CityPdEncounter,
) -> Result<(), MaterialRuntimeError> {
    let citation = encounter_citation(value).map_err(archive_error)?;
    if row.get::<_, String>("subject_kind") != "workplace"
        || row.get::<_, String>("subject_id") != value.subject_id.to_string()
        || row.get::<_, String>("grant_key") != encounter_key(value)
        || u64::try_from(row.get::<_, i64>("granted_tick")).ok() != Some(value.resolve_period)
        || row.get::<_, String>("provenance_source_id") != citation.source_id()
        || row.get::<_, String>("provenance_locator") != citation.locator()
    {
        return Err(MaterialRuntimeError::OrganizerStorage);
    }
    Ok(())
}

fn encounter_signal(value: &CityPdEncounter) -> Result<ArchiveSignal, SemanticArchiveError> {
    ArchiveSignal::try_new(
        encounter_key(value),
        format!("City PD came by in period {}", value.resolve_period),
        "The venue's public check-in log shows City PD at this workplace. It doesn't show whether our organizer was there.".into(),
        encounter_citation(value)?,
    )
}

fn subject_definitions(config: &OrganizerConfig) -> Vec<(ArchiveSubjectKind, u64, &str)> {
    let mut subjects: Vec<(ArchiveSubjectKind, u64, &str)> = vec![
        (
            ArchiveSubjectKind::Workplace,
            config.workplace_id,
            &config.workplace_label,
        ),
        (
            ArchiveSubjectKind::Organization,
            config.controlled_actor_id,
            &config.organization_label,
        ),
        (
            ArchiveSubjectKind::Organization,
            config.workplace_partner.actor_id,
            &config.workplace_partner.label,
        ),
        (
            ArchiveSubjectKind::Organization,
            config.neighborhood_partner.actor_id,
            &config.neighborhood_partner.label,
        ),
    ];
    subjects.extend(config.aid_bindings.iter().map(|b| {
        (
            ArchiveSubjectKind::Organization,
            b.partner.actor_id,
            b.partner.label.as_str(),
        )
    }));
    subjects
}

fn validate_subjects(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    config: &OrganizerConfig,
) -> Result<(), MaterialRuntimeError> {
    let rows = capture_subjects(client, campaign)?;
    validate_captured_subjects(&rows, config)
}

fn capture_subjects(
    client: &mut impl GenericClient,
    campaign: CampaignId,
) -> Result<Vec<Row>, MaterialRuntimeError> {
    Ok(client.query("SELECT actor_id,subject_kind,subject_id,title FROM babylon_state.organizer_subject_v1 WHERE campaign_id=$1", &[campaign.as_uuid()])?)
}

fn validate_captured_subjects(
    rows: &[Row],
    config: &OrganizerConfig,
) -> Result<(), MaterialRuntimeError> {
    let expected = subject_definitions(config);
    let actor = config.controlled_actor_id.to_string();
    if rows.len() != expected.len()
        || rows.iter().any(|row| {
            row.get::<_, String>("actor_id") != actor
                || !expected.iter().any(|(kind, id, label)| {
                    row.get::<_, String>("subject_kind") == kind.as_str()
                        && row.get::<_, String>("subject_id") == id.to_string()
                        && row.get::<_, String>("title") == *label
                })
        })
    {
        return Err(MaterialRuntimeError::OrganizerStorage);
    }
    Ok(())
}

fn insert_subjects(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    config: &OrganizerConfig,
) -> Result<(), MaterialRuntimeError> {
    let actor = config.controlled_actor_id.to_string();
    let initial_citation = ArchiveCitation::try_new(
        "designed-wayne-organizer-v1".into(),
        format!(
            "campaign/{}/content/{}",
            campaign.as_uuid(),
            hex(&config.content_digest)
        ),
    )
    .map_err(archive_error)?;
    for (kind, id, label) in subject_definitions(config) {
        client.execute("INSERT INTO babylon_state.organizer_subject_v1 (campaign_id,actor_id,subject_kind,subject_id,title) VALUES ($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING", &[campaign.as_uuid(),&actor,&kind.as_str(),&id.to_string(),&label])?;
        archive::insert_grant_row(
            client,
            campaign,
            kind.as_str(),
            &id.to_string(),
            "subject",
            0,
            &initial_citation,
        )
        .map_err(archive_error)?;
    }
    Ok(())
}

fn report_text(observation: &OrganizerObservation) -> String {
    let detail = match &observation.report {
        OrganizerReport::Partner { facts, .. } => facts.detail(),
        OrganizerReport::ReducedWork {
            previous_labor_hours,
            performed_labor_hours,
        } => format!(
            "The people here worked {performed_labor_hours} hours, down from {previous_labor_hours}. The report says nothing of shifts or pay."
        ),
        OrganizerReport::Work {
            performed_labor_hours,
            output_kg,
            previous_labor_hours,
            previous_output_kg,
        } => format!(
            "The people here worked {performed_labor_hours} hours and made {output_kg} kg. In the report before, hours were {} and kg made {}.",
            previous_labor_hours.map_or_else(|| "unknown".into(), |value| value.to_string()),
            previous_output_kg.map_or_else(|| "unknown".into(), |value| value.to_string())
        ),
        OrganizerReport::Maintenance {
            enabled_batches,
            consumed_batches,
            expired_batches,
        } => format!(
            "Repairs covered {enabled_batches} batches of work here: {consumed_batches} were used and {expired_batches} ran out unused. Whoever does the repairs keeps their own accounts to themselves."
        ),
    };
    format!(
        "Seen in period {}; it reached us in period {}. {detail}",
        observation.observed_period, observation.acquired_period
    )
}

const CALL_STRIKE: &str = "Called a strike";
const WITHDRAW_STRIKE: &str = "Took back the strike call";
const STRIKE_CALLED: &str = "The call was put to everyone who works there";
const STRIKE_WITHDRAWN: &str = "The call was withdrawn";
const CALL_RENT_STRIKE: &str = "Called a rent strike";
const END_RENT_STRIKE: &str = "Ended the rent strike";
const RENT_STRIKE_CALLED: &str = "The committee holds back its rent from the next rent day on";
const RENT_STRIKE_ENDED: &str = "The rent put aside goes to the landlord";

/// What the receipt's practice was, in words.
const fn practice_text(choice: OrganizerChoice) -> &'static str {
    match choice {
        OrganizerChoice::Collect => "Asked a group for money",
        OrganizerChoice::InviteToHearing(_) => {
            "Invited a delegation to the county's relief hearing"
        }
        OrganizerChoice::ReviewContact(_) => "Talked with a household about the county's review",
        OrganizerChoice::LocalAid => "Gave help nearby",
        OrganizerChoice::RemoteAid => "Sent help to another county",
        OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost) => {
            "Asked about the hours worked and what was made"
        }
        OrganizerChoice::Inquiry(OrganizerInquiry::MaintenanceReceived) => "Asked about repairs",
        OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(_)) => "Looked into a workplace",
        OrganizerChoice::Reinforce => "Visited people at the workplace",
        OrganizerChoice::OrganizeAt { .. } => "Organized at a workplace",
        OrganizerChoice::Hold => "Kept our routine",
        OrganizerChoice::PauseStanding => "Paused our neighborhood visits",
        OrganizerChoice::ResumeStanding => "Took up our neighborhood visits again",
        OrganizerChoice::CallStrike { .. } => CALL_STRIKE,
        OrganizerChoice::WithdrawStrike => WITHDRAW_STRIKE,
        OrganizerChoice::MeetTenants { .. } => "Met a landlord's tenants",
        OrganizerChoice::MeetOwners { .. } => "Met owners behind on their loans",
        OrganizerChoice::StandAtDoors { .. } => "Stood at the doors",
        OrganizerChoice::TakeIn => "Took in people without a home",
        OrganizerChoice::CallRentStrike { .. } => CALL_RENT_STRIKE,
        OrganizerChoice::EndRentStrike { .. } => END_RENT_STRIKE,
        OrganizerChoice::Agitate { .. } => "Agitated",
        OrganizerChoice::DeclareDoctrine { .. } => "Took up a line of doctrine",
        OrganizerChoice::DeclareCampaign { .. } => "Declared a campaign for the county's seats",
        OrganizerChoice::FileCandidacy { .. } => "Filed one of us for a county seat",
        OrganizerChoice::Canvass { .. } => "Went door to door",
        OrganizerChoice::SendMembers { .. } => "Told our members where to spend their hours",
        OrganizerChoice::SendToPrison { work: Some(_) } => {
            "Told our members to spend their hours on a prison"
        }
        OrganizerChoice::SendToPrison { work: None } => {
            "Brought our members' hours back from the prison"
        }
        OrganizerChoice::MoveBill { .. } => "Moved a bill from our seat",
        OrganizerChoice::Engage(_) => "Met them in the street",
    }
}

fn receipt_text(receipt: &OrganizerReceipt) -> String {
    let practice = practice_text(receipt.choice);
    let outcome = match receipt.outcome {
        OrganizerOutcome::CollectionCompleted => "They gave. The money pays for help we give later",
        OrganizerOutcome::CollectionRefused => {
            "They gave nothing, and our routine didn't run in its place"
        }
        OrganizerOutcome::AidScheduled => {
            "The gift was promised, and goes out with the next period"
        }
        OrganizerOutcome::AidAwaitingSupport => "It's still on its way",
        OrganizerOutcome::NoQualifyingSupport => {
            "Nothing arrived, so there was no work to do together"
        }
        OrganizerOutcome::AidPracticeCompleted => "They worked on it with us",
        OrganizerOutcome::AidPracticeUncompleted => "They didn't work on it with us",
        OrganizerOutcome::EvidenceObtained => "We got a report",
        OrganizerOutcome::HearingInvitationIssued => "The invitation reached them",
        OrganizerOutcome::ReviewContactMade => "We reached one household",
        OrganizerOutcome::EvidenceWithheld => "We got no report",
        OrganizerOutcome::ContactCompleted => "We met",
        OrganizerOutcome::ContactUncompleted => "We didn't get to meet",
        OrganizerOutcome::InsufficientTime => "We had too few hours for it",
        OrganizerOutcome::StandingPaused => "Our visits are paused",
        OrganizerOutcome::StandingResumed => "Our visits go on again",
        OrganizerOutcome::StrikeCalled => STRIKE_CALLED,
        OrganizerOutcome::StrikeWithdrawn => STRIKE_WITHDRAWN,
        OrganizerOutcome::TenantsMet => "The tenants met; homes joined their committee",
        OrganizerOutcome::OwnersMet => {
            "Owners behind on their loans met; homes joined their committee"
        }
        OrganizerOutcome::DoorsHeld => "People gathered to stand at the doors",
        OrganizerOutcome::TakenIn => "Members made room for people without a home",
        OrganizerOutcome::RentStrikeCalled => RENT_STRIKE_CALLED,
        OrganizerOutcome::RentStrikeEnded => RENT_STRIKE_ENDED,
        OrganizerOutcome::AgitationHeld => "People there and around it are readier to act",
        OrganizerOutcome::DoctrineDeclared => "We hold it now",
        OrganizerOutcome::DoctrineStudied => "We studied it, and don't hold it yet",
        OrganizerOutcome::DoctrineNotDeclared => {
            "We couldn't take it up: a line it rests on had lapsed, or it isn't open yet"
        }
        OrganizerOutcome::DoctrineFundsShort => "We couldn't take it up: we didn't have the money",
        OrganizerOutcome::AidResponseRetained => "What they said before still stands",
        OrganizerOutcome::NoAuthorizedPractice => "We had nothing planned",
        OrganizerOutcome::WorkplaceContactMade => {
            "We invited the people paid there who were ready to act"
        }
        OrganizerOutcome::WorkplaceInvestigated => "We know now what a strike there would do",
        OrganizerOutcome::CampaignDeclared => "The campaign and what we promise are public",
        OrganizerOutcome::CandidacyFiled => "They're on the ballot, and we owe the county the fee",
        OrganizerOutcome::FilingFeeShort => {
            "Nobody was filed: we didn't have the money for the fee"
        }
        OrganizerOutcome::CanvassMade => "We talked with people at their doors",
        OrganizerOutcome::MembersSent => "They go where we asked",
        OrganizerOutcome::BillMoved => "The county votes on it next",
        OrganizerOutcome::Engaged => "The fight is over, and our record keeps every card played",
    };
    let response = match receipt.partner_response {
        OrganizerPartnerResponse::Participated => "they took part",
        OrganizerPartnerResponse::Refused => "they said no",
        OrganizerPartnerResponse::NoResponse => "they didn't answer",
        OrganizerPartnerResponse::UnableToParticipate => "they couldn't take part",
        OrganizerPartnerResponse::NotRequested => "we didn't ask for one",
    };
    let source = if receipt.commitment_id.is_some() {
        if receipt.standing_work {
            "a plan of ours for our routine"
        } else {
            "a plan of ours"
        }
    } else {
        "our routine"
    };
    format!(
        "Period {}: {practice}\nWhere it came from: {source}\nWhat came of it: {outcome}\nTime spent: {} organizer-hours\nTheir answer: {response}",
        receipt.period, receipt.hours_spent
    )
}

/// Existing Archive-worker producer for committed, period-specific organizer evidence.
pub struct OrganizerDossierProducer {
    config: Config,
    foundation: EconomicAdmissionOwner,
    cold_foundation: Mutex<Option<(CampaignId, CampaignFoundation)>>,
    closed: Mutex<Option<ClosedPeriodPages>>,
}

/// What the organizer's pages of one closed period are written from, and no more of its world.
#[derive(Clone, Debug)]
struct OrganizerPageSource {
    config: OrganizerConfig,
    journal: OrganizerPeriodJournal,
    encounters: Vec<CityPdEncounter>,
    county_session: Option<(CountyReviewConfig, SessionRecord)>,
}

impl OrganizerPageSource {
    /// None where the campaign has no organizer.
    fn of(register: &MaterialWorldRegister) -> Result<Option<Self>, SemanticArchiveError> {
        if register.organizer_state().is_none() {
            return Ok(None);
        }
        Ok(Some(Self {
            config: register
                .organizer_config()
                .ok_or(SemanticArchiveError::StoredPageMismatch)?
                .clone(),
            journal: register
                .organizer_journal()
                .ok_or(SemanticArchiveError::StoredPageMismatch)?
                .clone(),
            encounters: crate::organizer_runtime::encounter::projections(register)
                .map_err(archive_register_error)?,
            county_session: register.county_review().and_then(|county| {
                let session = county.state().last_session.clone()?;
                Some((county.config().clone(), session))
            }),
        }))
    }
}

/// A period the running game has just closed, as its own pages read it (ADR465 R4). The game hands it to the
/// Archive's writer, which then reads no world again. It counts only for the receipt with the same content.
#[derive(Clone, Debug)]
pub(crate) struct ClosedPeriodPages {
    tick: u64,
    content_hash: [u8; 32],
    source: Option<OrganizerPageSource>,
}

impl ClosedPeriodPages {
    pub(crate) fn of(
        tick: u64,
        content_hash: [u8; 32],
        register: &MaterialWorldRegister,
    ) -> Result<Self, SemanticArchiveError> {
        Ok(Self {
            tick,
            content_hash,
            source: OrganizerPageSource::of(register)?,
        })
    }

    /// A period without pages, for the tests of who gets it.
    #[cfg(test)]
    pub(crate) const fn without_pages(tick: u64, content_hash: [u8; 32]) -> Self {
        Self {
            tick,
            content_hash,
            source: None,
        }
    }

    pub(crate) const fn tick(&self) -> u64 {
        self.tick
    }

    /// Whether this is the very period the receipt was written for.
    pub(crate) fn matches(&self, receipt: &PendingArchiveReceipt) -> bool {
        self.tick == receipt.resolve_tick() && &self.content_hash == receipt.tick_content_hash()
    }
}

impl OrganizerDossierProducer {
    /// Bind the writer connection used by the existing Archive worker.
    #[must_use]
    pub fn new(config: &Config) -> Self {
        Self {
            config: config.clone(),
            foundation: EconomicAdmissionOwner::default(),
            cold_foundation: Mutex::new(None),
            closed: Mutex::new(None),
        }
    }

    pub(crate) fn from_captured(
        config: &Config,
        campaign: CampaignId,
        foundation: CampaignFoundation,
    ) -> Self {
        Self {
            config: config.clone(),
            foundation: EconomicAdmissionOwner::default(),
            cold_foundation: Mutex::new(Some((campaign, foundation))),
            closed: Mutex::new(None),
        }
    }

    /// Whether a period read from the database left its founding here.
    #[cfg(test)]
    pub(crate) fn holds_a_founding(&self) -> bool {
        self.foundation.holds_any()
    }

    /// Take in the period the game has just closed, for the receipt that waits for its pages.
    pub(crate) fn hand(&self, closed: ClosedPeriodPages) {
        *self.closed.lock().unwrap_or_else(PoisonError::into_inner) = Some(closed);
    }

    /// Give back the founding and the period handed in. A receipt without its period reads the founding again.
    pub(crate) fn let_go(&self) {
        self.foundation.let_go();
        let founding = self
            .cold_foundation
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let closed = self
            .closed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop((founding, closed));
    }

    /// The period handed in for this receipt, if it is the same one.
    fn closed_for(&self, receipt: &PendingArchiveReceipt) -> Option<ClosedPeriodPages> {
        self.closed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .filter(|closed| closed.matches(receipt))
    }
}

pub(crate) fn archive_register_error(error: MaterialRuntimeError) -> SemanticArchiveError {
    match error {
        MaterialRuntimeError::Database(error)
        | MaterialRuntimeError::DatabaseLockRefused(error)
        | MaterialRuntimeError::DatabaseStatementCanceled(error) => {
            archive::database("read organizer Archive register", &error)
        }
        MaterialRuntimeError::Graph(
            crate::RustPersistenceRuntimeError::Database {
                operation,
                diagnostic: Some(diagnostic),
            }
            | crate::RustPersistenceRuntimeError::TerritoryCountyMap(
                crate::territory_county_map::TerritoryCountyMapError::Database {
                    operation,
                    diagnostic: Some(diagnostic),
                },
            ),
        ) => SemanticArchiveError::Database {
            operation,
            diagnostic,
        },
        _ => SemanticArchiveError::StoredPageMismatch,
    }
}

impl ArchiveDossierProducer for OrganizerDossierProducer {
    fn produce(
        &self,
        campaign: Uuid,
        receipt: &PendingArchiveReceipt,
        _knowledge: &ArchiveKnowledge,
        page_budget: usize,
    ) -> Result<ArchiveProducerOutcome, SemanticArchiveError> {
        let mut config = self.config.clone();
        let options = format!(
            "{} -c idle_in_transaction_session_timeout=5000ms",
            config.get_options().unwrap_or("")
        );
        config.options(&options);
        let mut client = config
            .connect(NoTls)
            .map_err(|e| archive::database("connect organizer Archive producer", &e))?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .map_err(|e| archive::database("begin organizer Archive read", &e))?;
        let closed = self.closed_for(receipt);
        let captured = if let Some(closed) = &closed {
            capture_handed_pages(&mut transaction, campaign, receipt, page_budget, closed)?
        } else {
            capture_organizer_pages(&mut transaction, campaign, receipt, page_budget)?
        };
        transaction
            .commit()
            .map_err(|e| archive::database("finish organizer Archive capture", &e))?;
        drop(client);
        if let Some(closed) = closed {
            return captured.render(closed.source.as_ref());
        }
        let campaign = CampaignId::from_uuid(campaign);
        let candidate = self
            .foundation
            .candidate(campaign)
            .map_err(|_| SemanticArchiveError::StoredPageMismatch)?
            .map(ArchiveFoundationCandidate::Admitted);
        let candidate = if candidate.is_some() || captured.register.is_none() {
            candidate
        } else {
            let mut cold = self
                .cold_foundation
                .lock()
                .map_err(|_| SemanticArchiveError::StoredPageMismatch)?;
            if cold.as_ref().is_some_and(|(bound, _)| *bound != campaign) {
                return Err(SemanticArchiveError::StoredPageMismatch);
            }
            cold.take()
                .map(|(_, graph)| ArchiveFoundationCandidate::Graph(Box::new(graph)))
        };
        let (outcome, admitted) = captured.admit_and_render(candidate)?;
        if let Some(admitted) = admitted {
            self.foundation
                .publish(campaign, admitted)
                .map_err(|_| SemanticArchiveError::StoredPageMismatch)?;
        }
        Ok(outcome)
    }
}

/// Owns only exact snapshot rows; detached admission and rendering cannot query SQL.
pub(crate) struct CapturedOrganizerPages {
    tick: u64,
    content_hash: [u8; 32],
    page_budget: usize,
    subjects: Vec<Row>,
    register: Option<CapturedArchiveOrganizerRegister>,
}

pub(crate) fn capture_organizer_pages(
    client: &mut impl GenericClient,
    campaign: Uuid,
    receipt: &PendingArchiveReceipt,
    page_budget: usize,
) -> Result<CapturedOrganizerPages, SemanticArchiveError> {
    let mut captured = capture_waiting_pages(client, campaign, receipt, page_budget)?;
    if captured.waits_for_pages() {
        captured.register = Some(
            crate::material_runtime::capture_archive_organizer_register(
                client,
                CampaignId::from_uuid(campaign),
                receipt,
            )
            .map_err(archive_register_error)?
            .ok_or(SemanticArchiveError::StoredPageMismatch)?,
        );
    }
    Ok(captured)
}

/// The pages the receipt still waits for, for a period the game handed over. Their subjects are stored rows, so
/// they are checked against the campaign's own as they are when the whole period is read.
fn capture_handed_pages(
    client: &mut impl GenericClient,
    campaign: Uuid,
    receipt: &PendingArchiveReceipt,
    page_budget: usize,
    closed: &ClosedPeriodPages,
) -> Result<CapturedOrganizerPages, SemanticArchiveError> {
    let captured = capture_waiting_pages(client, campaign, receipt, page_budget)?;
    if let Some(source) = closed
        .source
        .as_ref()
        .filter(|_| captured.waits_for_pages())
    {
        validate_subjects(client, CampaignId::from_uuid(campaign), &source.config)
            .map_err(archive_register_error)?;
    }
    Ok(captured)
}

/// The pages the receipt still waits for, without the world they are written from.
fn capture_waiting_pages(
    client: &mut impl GenericClient,
    campaign: Uuid,
    receipt: &PendingArchiveReceipt,
    page_budget: usize,
) -> Result<CapturedOrganizerPages, SemanticArchiveError> {
    let tick = i64::try_from(receipt.resolve_tick())
        .map_err(|_| SemanticArchiveError::InvalidVerifiedTick)?;
    let subjects = client.query("SELECT s.actor_id,s.subject_kind,s.subject_id,s.title FROM babylon_state.organizer_subject_v1 s WHERE campaign_id=$1 AND NOT EXISTS(SELECT 1 FROM babylon_meta.archive_page_revision_v2 p WHERE p.campaign_id=s.campaign_id AND p.subject_kind=s.subject_kind AND p.subject_id=s.subject_id AND p.effective_tick=$2) ORDER BY subject_kind,subject_id", &[&campaign,&tick]).map_err(|e|archive::database("read organizer report subjects",&e))?;
    Ok(CapturedOrganizerPages {
        tick: receipt.resolve_tick(),
        content_hash: *receipt.tick_content_hash(),
        page_budget,
        subjects,
        register: None,
    })
}

impl CapturedOrganizerPages {
    /// Whether there is any page to write, and room for one.
    const fn waits_for_pages(&self) -> bool {
        !self.subjects.is_empty() && self.page_budget != 0
    }

    pub(crate) fn admit_and_render(
        mut self,
        cached: Option<ArchiveFoundationCandidate>,
    ) -> Result<(ArchiveProducerOutcome, Option<EconomicContentHandle>), SemanticArchiveError> {
        let Some(captured) = self.register.take() else {
            return Ok((self.none_written(self.subjects.len())?, None));
        };
        let (register, admitted) = captured.admit(cached).map_err(archive_register_error)?;
        let source = OrganizerPageSource::of(&register)?;
        drop(register);
        Ok((self.render(source.as_ref())?, Some(admitted)))
    }

    fn none_written(
        &self,
        remaining: usize,
    ) -> Result<ArchiveProducerOutcome, SemanticArchiveError> {
        let batch = ArchiveDirtyBatch::try_new(self.tick, self.content_hash, Vec::new())?;
        Ok(ArchiveProducerOutcome::new(batch, remaining))
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one ordered render joins every retained organizer evidence family into its page batch"
    )]
    fn render(
        self,
        source: Option<&OrganizerPageSource>,
    ) -> Result<ArchiveProducerOutcome, SemanticArchiveError> {
        if !self.waits_for_pages() {
            return self.none_written(self.subjects.len());
        }
        let Some(source) = source else {
            return self.none_written(0);
        };
        let _render_timing = Timing::start(Stage::ArchiveOrganizerRendering, self.tick);
        let receipt = PendingArchiveReceipt::try_new(self.tick, self.content_hash)?;
        let page_budget = self.page_budget;
        let subjects = self.subjects;
        let total = subjects.len();
        let mut pages = Vec::new();
        let OrganizerPageSource {
            config,
            journal,
            encounters,
            county_session,
        } = source;
        let mut observations = report_rows(config, journal).collect::<Vec<_>>();
        observations.sort_by_key(|row| (row.acquired_period, row.observation_id));
        let mut receipts = journal
            .periods
            .iter()
            .flat_map(OrganizerPeriodJournalEntries::receipts)
            .collect::<Vec<_>>();
        receipts.sort_by_key(|row| (row.period, row.receipt_id));
        let aid_by_receipt: BTreeMap<_, _> = journal
            .periods
            .iter()
            .flat_map(|entries| entries.aid_receipts.iter())
            .map(|row| (row.practice.receipt_id, row))
            .collect();
        let collection_by_receipt: BTreeMap<_, _> = journal
            .periods
            .iter()
            .flat_map(|entries| entries.collection_receipts.iter())
            .map(|row| (row.practice.receipt_id, row))
            .collect();
        for row in subjects.into_iter().take(page_budget) {
            let actor: String = row.get(0);
            let kind: String = row.get(1);
            let id: String = row.get(2);
            let title: String = row.get(3);
            let mut signals = Vec::new();
            for observation in observations.iter().copied().filter(|observation| {
                observation.actor_id.to_string() == actor
                    && report_subject_kind(observation).as_str() == kind
                    && observation.acquired_period <= self.tick
                    && observation.subject_id.to_string() == id
            }) {
                signals.push(PageEvidence::Report(observation));
            }
            if kind == "workplace" {
                for encounter in encounters.iter().filter(|value| {
                    value.controlled_actor_id.to_string() == actor
                        && value.subject_id.to_string() == id
                        && value.resolve_period <= self.tick
                }) {
                    signals.push(PageEvidence::Encounter(encounter));
                }
            } else {
                if kind == "organization"
                    && actor == id
                    && actor == config.controlled_actor_id.to_string()
                {
                    signals.extend(
                        hearing_evidence(journal, self.tick)
                            .map(|row| PageEvidence::Hearing(config.controlled_actor_id, row)),
                    );
                    signals.extend(
                        county_session
                            .as_ref()
                            .filter(|(_, session)| session.period == self.tick)
                            .map(|(county_config, session)| {
                                PageEvidence::CountySession(
                                    config.controlled_actor_id,
                                    county_config,
                                    session,
                                )
                            }),
                    );
                }
                let matching_receipts = receipts
                    .iter()
                    .copied()
                    .filter(|value| value.actor_id.to_string() == actor && actor == id);
                for value in matching_receipts {
                    if let Some(collection) = collection_by_receipt.get(&value.receipt_id) {
                        signals.push(PageEvidence::Collection(collection));
                        continue;
                    }
                    let aid = aid_by_receipt.get(&value.receipt_id);
                    signals.push(match aid {
                        Some(row) => PageEvidence::Aid(row),
                        None => PageEvidence::Practice(value),
                    });
                }
            }
            let kind = crate::archive::decode_subject_kind(&kind)?;
            let subject = ArchiveSubject::try_new(kind, id, title)?;
            let links = home_links(config, subject.page_ref())?;
            pages.push(organizer_page(subject, &receipt, signals, links)?);
        }
        let remaining = total.saturating_sub(pages.len());
        Ok(ArchiveProducerOutcome::new(
            ArchiveDirtyBatch::try_new(
                receipt.resolve_tick(),
                *receipt.tick_content_hash(),
                pages,
            )?,
            remaining,
        ))
    }
}

#[derive(Clone, Copy)]
enum HearingEvidence<'a> {
    Minutes(&'a OrganizerHearingReceipt),
    Review(&'a OrganizerHearingReceipt, &'a OrganizerHearingReview),
}

fn hearing_evidence(
    journal: &OrganizerPeriodJournal,
    through: u64,
) -> impl Iterator<Item = HearingEvidence<'_>> {
    let hearing = journal
        .periods
        .iter()
        .find_map(|entries| entries.hearing.as_ref())
        .filter(|hearing| hearing.period <= through);
    let review = journal
        .periods
        .iter()
        .find_map(|entries| entries.hearing_review.as_ref())
        .filter(|review| review.period <= through);
    hearing.into_iter().flat_map(move |hearing| {
        std::iter::once(HearingEvidence::Minutes(hearing))
            .chain(review.map(|review| HearingEvidence::Review(hearing, review)))
    })
}

impl HearingEvidence<'_> {
    fn period(self) -> u64 {
        match self {
            Self::Minutes(hearing) => hearing.period,
            Self::Review(_, review) => review.period,
        }
    }

    fn key(self) -> String {
        match self {
            Self::Minutes(hearing) => format!("hearing-{}", hex(&hearing.receipt_id)),
            Self::Review(_, review) => {
                format!("hearing-review-{}", hex(&review.hearing_receipt_id))
            }
        }
    }

    fn citation(self, actor: u64) -> Result<ArchiveCitation, SemanticArchiveError> {
        match self {
            Self::Minutes(hearing) => {
                citation(actor, hearing.period, hearing.period, &hearing.receipt_id)
            }
            Self::Review(_, review) => {
                ArchiveCitation::try_new(
                    "committed-organizer-hearing-review-v1".into(),
                    format!(
                    "source-actor/{actor}/observed-period/{}/acquired-period/{}/hearing-receipt/{}",
                    review.period, review.period, hex(&review.hearing_receipt_id)
                ),
                )
            }
        }
    }

    fn signal(self, actor: u64) -> Result<ArchiveSignal, SemanticArchiveError> {
        match self {
            Self::Minutes(hearing) => hearing_signal(actor, hearing),
            Self::Review(hearing, review) => {
                let report = match review.speaker_actor_ids.as_slice() {
                    [] => "The county's record has no agreed speaking turns.".into(),
                    [first, reply] => format!(
                        "The county's record gives the opening turn to {} and the reply to {}.",
                        hearing_actor_label(hearing, *first)?,
                        hearing_actor_label(hearing, *reply)?,
                    ),
                    _ => return Err(SemanticArchiveError::StoredPageMismatch),
                };
                ArchiveSignal::try_new(
                    self.key(),
                    format!("County relief review agenda from period {}", review.period),
                    report,
                    self.citation(actor)?,
                )
            }
        }
    }
}

enum PageEvidence<'a> {
    Hearing(u64, HearingEvidence<'a>),
    CountySession(u64, &'a CountyReviewConfig, &'a SessionRecord),
    Report(&'a OrganizerObservation),
    Encounter(&'a CityPdEncounter),
    Practice(&'a OrganizerReceipt),
    Collection(&'a OrganizerCollectionResolution),
    Aid(&'a OrganizerAidResolutionReceipt),
}

impl PageEvidence<'_> {
    fn period(&self) -> u64 {
        match self {
            Self::Hearing(_, row) => row.period(),
            Self::CountySession(_, _, record) => record.period,
            Self::Report(r) => r.acquired_period,
            Self::Encounter(r) => r.resolve_period,
            Self::Practice(r) => r.period,
            Self::Collection(r) => r.practice.period,
            Self::Aid(r) => r.practice.period,
        }
    }
    fn signal(&self) -> Result<ArchiveSignal, SemanticArchiveError> {
        match self {
            Self::Hearing(actor, row) => row.signal(*actor),
            Self::CountySession(actor, config, record) => {
                county_session_signal(*actor, config, record)
            }
            Self::Report(r) => observation_signal(r),
            Self::Encounter(r) => encounter_signal(r),
            Self::Practice(r) => practice_signal(r),
            Self::Collection(r) => collection_signal(r),
            Self::Aid(r) => aid_signal(r),
        }
    }
}

/// Link only the two founding subjects, independently of where any strike was called.
fn home_links(
    config: &OrganizerConfig,
    subject: &ArchivePageRef,
) -> Result<Vec<ArchiveLink>, SemanticArchiveError> {
    let (kind, id, label) = match subject.kind() {
        ArchiveSubjectKind::Organization
            if subject.id() == config.controlled_actor_id.to_string() =>
        {
            (
                ArchiveSubjectKind::Workplace,
                config.workplace_id,
                format!("Home workplace · {}", config.workplace_label),
            )
        }
        ArchiveSubjectKind::Workplace if subject.id() == config.workplace_id.to_string() => (
            ArchiveSubjectKind::Organization,
            config.controlled_actor_id,
            format!("Organizing group · {}", config.organization_label),
        ),
        _ => return Ok(Vec::new()),
    };
    let target = ArchivePageRef::try_new(kind, id.to_string())?;
    Ok(vec![ArchiveLink::try_new(target, label)?])
}

fn organizer_page(
    subject: ArchiveSubject,
    receipt: &PendingArchiveReceipt,
    mut evidence: Vec<PageEvidence<'_>>,
    links: Vec<ArchiveLink>,
) -> Result<ArchivePageInput, SemanticArchiveError> {
    evidence.retain(|e| e.period() <= receipt.resolve_tick());
    // Each earlier receipt keeps its own revision. Select this receipt's newest
    // eligible facts before building text, retaining canonical order within ties.
    let skip = evidence.len().saturating_sub(archive::MAX_SIGNALS);
    if skip > 0 {
        evidence.sort_by_key(PageEvidence::period);
    }
    let signals = evidence
        .iter()
        .skip(skip)
        .map(PageEvidence::signal)
        .collect::<Result<Vec<_>, _>>()?;
    ArchivePageInput::try_new(
        subject,
        receipt.resolve_tick(),
        *receipt.tick_content_hash(),
        "What have we learned and done here, and what do we look at next? The game made up these \
         organizations and this workplace."
            .into(),
        signals,
        links,
    )
}

fn observation_signal(
    observation: &OrganizerObservation,
) -> Result<ArchiveSignal, SemanticArchiveError> {
    ArchiveSignal::try_new(
        format!("report-{}", hex(&observation.observation_id)),
        format!(
            "{} from period {}",
            match &observation.report {
                OrganizerReport::Partner { facts, .. } => facts.title(),
                _ => "What we learned at the workplace",
            },
            observation.observed_period
        ),
        report_text(observation),
        observation_citation(observation)?,
    )
}

fn hearing_actor_label(
    hearing: &OrganizerHearingReceipt,
    actor: u64,
) -> Result<&str, SemanticArchiveError> {
    [&hearing.claimant, &hearing.partner]
        .into_iter()
        .find(|seat| seat.actor_id == actor)
        .map(|seat| seat.label.as_str())
        .ok_or(SemanticArchiveError::StoredPageMismatch)
}

fn hearing_signal(
    actor: u64,
    hearing: &OrganizerHearingReceipt,
) -> Result<ArchiveSignal, SemanticArchiveError> {
    use babylon_practice_contract::{OrganizerHearingOffer, OrganizerHearingOutcome};

    let mut minutes = match hearing.outcome {
        OrganizerHearingOutcome::Settled
            if hearing.offer == Some(OrganizerHearingOffer::ClaimantOnly) =>
        {
            "The claimant delegate accepted both review turns for the claimant households."
        }
        OrganizerHearingOutcome::Settled => "Both delegates agreed to share the next review.",
        OrganizerHearingOutcome::ReferredToMembers => {
            "Members must decide whether to accept the proposed terms."
        }
        OrganizerHearingOutcome::NoOffer => "The hearing closed without a proposal.",
        OrganizerHearingOutcome::NoQuorum => {
            "A required delegation was absent when the offer came up."
        }
    }
    .to_owned();
    let seats = [&hearing.claimant, &hearing.partner];
    for statement in &hearing.testimony {
        let seat = seats
            .iter()
            .find(|seat| seat.actor_id == statement.actor_id)
            .ok_or(SemanticArchiveError::StoredPageMismatch)?;
        minutes.push(' ');
        write!(
            minutes,
            "{} spoke for {} households in {}. Their demand was “{}”",
            statement.delegate_label,
            seat.delegation.authorizing_households,
            seat.label,
            statement.claim
        )
        .expect("writing to a String cannot fail");
    }
    if let [first, reply] = hearing.review_access_actor_ids.as_slice() {
        write!(
            minutes,
            " The agreement reserves the opening for {} and the reply for {} at the period {} review.",
            hearing_actor_label(hearing, *first)?,
            hearing_actor_label(hearing, *reply)?,
            hearing.review_period,
        )
        .expect("writing to a String cannot fail");
    }
    let evidence = HearingEvidence::Minutes(hearing);
    ArchiveSignal::try_new(
        evidence.key(),
        format!("Relief hearing minutes from period {}", hearing.period),
        minutes,
        evidence.citation(actor)?,
    )
}

/// The grant key of one held county review session.
fn county_session_key(record: &SessionRecord) -> String {
    format!("county-review-{}", record.period)
}

/// The citation of one held county review session, shared by its page signal and its grant row.
fn county_session_citation(
    actor: u64,
    record: &SessionRecord,
) -> Result<ArchiveCitation, SemanticArchiveError> {
    ArchiveCitation::try_new(
        "committed-county-review-session-v1".into(),
        format!(
            "source-actor/{actor}/observed-period/{0}/acquired-period/{0}/county-session/{0}",
            record.period
        ),
    )
}

/// One held session of the county review: its public record, on the organization's page. The
/// session is the county's own act, but the page shows only atoms whose grant the page holds, so
/// the session is granted to the organization when it is held, like the hearing minutes.
fn county_session_signal(
    actor: u64,
    config: &CountyReviewConfig,
    record: &SessionRecord,
) -> Result<ArchiveSignal, SemanticArchiveError> {
    ArchiveSignal::try_new(
        county_session_key(record),
        format!("County review session, period {}", record.period),
        crate::organizer_runtime::county_review::session_signal_text(config, record)?,
        county_session_citation(actor, record)?,
    )
}

fn practice_signal(receipt: &OrganizerReceipt) -> Result<ArchiveSignal, SemanticArchiveError> {
    ArchiveSignal::try_new(
        format!("practice-{}", hex(&receipt.receipt_id)),
        format!("What we did in period {}", receipt.period),
        receipt_text(receipt),
        citation(
            receipt.actor_id,
            receipt.period,
            receipt.period,
            &receipt.receipt_id,
        )?,
    )
}

/// A resolved act on the organization's page. It establishes neither turnout nor a settlement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrganizerStoppage {
    /// The organization put a call to the workplace.
    Called,
    /// The organization took a workplace call back.
    Withdrawn,
    /// The organization called a rent strike (ADR430 R6).
    RentCalled,
    /// The organization ended a rent strike. This does not identify a particular prior call.
    RentEnded,
}

impl OrganizerStoppage {
    /// Rent and workplace actions have separate histories, even in the same period.
    #[must_use]
    pub const fn is_rent(self) -> bool {
        matches!(self, Self::RentCalled | Self::RentEnded)
    }
}

/// One retained practice receipt, without the private ledger or the rest of the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrganizerStoppageEvidence {
    /// The recorded outcome, independent of any other receipt.
    pub action: OrganizerStoppage,
    /// When the actor performed the practice.
    pub observed_period: u64,
    /// When the actor learned of the outcome, the same period for its own actions.
    pub acquired_period: u64,
    /// When the retained page revision took effect.
    pub published_period: u64,
    /// The original practice grant, including its receipt identity.
    pub grant_key: String,
    /// The actor, observation, acquisition and receipt locator granted to the page.
    pub citation: ArchiveCitation,
}

impl ArchiveDossierRead {
    /// Read only the verified page already granted to this organization at the requested close.
    ///
    /// Return `None` on an absent or stale page, mismatched identity or invalid practice provenance.
    /// The page is bounded. An empty list says nothing about older revisions. Separate calls and
    /// withdrawals stay separate even when one follows the other.
    #[must_use]
    pub fn organizer_stoppages(
        &self,
        expected: &ArchiveReadScope,
        actor: u64,
    ) -> Option<Vec<OrganizerStoppageEvidence>> {
        let ArchiveDossierState::Ready {
            page,
            verified_through_tick,
        } = &self.state
        else {
            return None;
        };
        let source = &page.content_source;
        if self.scope != *expected
            || expected.tick_content_hash().is_none()
            || self.subject.kind() != ArchiveSubjectKind::Organization
            || self.subject.id() != actor.to_string()
            || *verified_through_tick != expected.tick()
            || self.processed_tick < expected.tick()
            || self.processed_tick > self.durable_tick
            || source.campaign_id() != expected.campaign_id()
            || source.tick_content_hash().is_none()
            || source.tick() > page.effective_tick
            || page.effective_tick > expected.tick()
            || (source.tick() == expected.tick() && source != expected)
        {
            return None;
        }
        let mut events = Vec::new();
        let mut seen = BTreeSet::new();
        for signal in &page.signals {
            let Some((action, period)) = stoppage_outcome(signal) else {
                continue;
            };
            let key = signal.grant_key();
            let id = key.strip_prefix("practice-")?;
            if period == 0
                || period > source.tick()
                || id.len() != 64
                || !id
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                || !seen.insert(key)
                || signal.label() != format!("What we did in period {period}")
                || signal.citation() != &receipt_citation(actor, period, period, id).ok()?
                || !page.citations.contains(signal.citation())
            {
                return None;
            }
            events.push(OrganizerStoppageEvidence {
                action,
                observed_period: period,
                acquired_period: period,
                published_period: page.effective_tick,
                grant_key: key.to_owned(),
                citation: signal.citation().clone(),
            });
        }
        events.sort_by(|a, b| {
            (a.observed_period, &a.grant_key).cmp(&(b.observed_period, &b.grant_key))
        });
        Some(events)
    }
}

// Only a resolved action can qualify. A planned call with insufficient time has the same first line.
fn stoppage_outcome(signal: &ArchiveSignal) -> Option<(OrganizerStoppage, u64)> {
    let mut lines = signal.value().lines();
    let (period, practice) = lines.next()?.strip_prefix("Period ")?.split_once(": ")?;
    if lines.next()? != "Where it came from: a plan of ours" {
        return None;
    }
    let outcome = lines.next()?.strip_prefix("What came of it: ")?;
    let action = match (practice, outcome) {
        (CALL_STRIKE, STRIKE_CALLED) => OrganizerStoppage::Called,
        (WITHDRAW_STRIKE, STRIKE_WITHDRAWN) => OrganizerStoppage::Withdrawn,
        (CALL_RENT_STRIKE, RENT_STRIKE_CALLED) => OrganizerStoppage::RentCalled,
        (END_RENT_STRIKE, RENT_STRIKE_ENDED) => OrganizerStoppage::RentEnded,
        _ => return None,
    };
    Some((action, period.parse().ok()?))
}

// Only public support facts are selected from the authenticated full row.
// Policy, authority digests, household IDs and private account balances stay absent.
struct AidSupportEvidence<'a> {
    admission: u64,
    dispatch: u64,
    resolution: u64,
    status: OrganizerFoodDelivery,
    cash_status: OrganizerAidCashStatus,
    material_postings: &'a OrganizerAidMaterialPostings,
}

/// A sum of money in dollars and cents, rounded down to the cent.
fn dollars(micros: impl Into<i128>) -> String {
    let cents = micros.into() / 10_000;
    format!("${}.{:02}", cents / 100, cents % 100)
}

/// What came of the money in a gift, on the day it was sent.
const fn cash_text(status: OrganizerAidCashStatus) -> &'static str {
    match status {
        OrganizerAidCashStatus::NotRequested => "We offered no money.",
        OrganizerAidCashStatus::Granted => "The money went through when it was sent.",
        OrganizerAidCashStatus::Unfunded => "We didn't have the money when it was due.",
        OrganizerAidCashStatus::ReceivingRefused => "They turned the money away.",
    }
}

fn aid_support_text(evidence: &AidSupportEvidence<'_>) -> String {
    let support = match evidence.status {
        OrganizerFoodDelivery::NotRequested => "We sent no food.".into(),
        OrganizerFoodDelivery::AwaitingDelivery =>
            "The food is still on its way.".into(),
        OrganizerFoodDelivery::ReceivingRefused => "They turned the food away.".into(),
        OrganizerFoodDelivery::TerminalFailure =>
            "No food reached them, and none is on its way.".into(),
        OrganizerFoodDelivery::Granted { granted_quantity } => format!(
            "{granted_quantity} units of food reached them. Whether to take part is their own choice."
        ),
    };
    format!(
        "We decided on it in period {}, it left in period {}, and this is how it stood in period {}.\n{support}\nIn period {}, {} units of food left us, {} were lost on the way, and our households gave {} hours to send them. We paid them {}. {}\nThe record doesn't show whether they ate more for it, or had more time. Help doesn't oblige them to agree with us or to take part.",
        evidence.admission,
        evidence.dispatch,
        evidence.resolution,
        evidence.resolution,
        evidence.material_postings.dispatched_quantity,
        evidence.material_postings.lost_quantity,
        evidence.material_postings.fulfillment_hours,
        dollars(evidence.material_postings.payer_cash_granted_micros),
        cash_text(evidence.cash_status),
    )
}

fn aid_signal(row: &OrganizerAidResolutionReceipt) -> Result<ArchiveSignal, SemanticArchiveError> {
    let evidence = AidSupportEvidence {
        admission: row.authorization.gift.commitment.command.expected_period,
        dispatch: row.authorization.dispatch_period,
        resolution: row.support.period,
        status: row.support.status.into(),
        cash_status: row.support.cash_status,
        material_postings: &row.support.material_postings,
    };
    // Keep the existing actor-scoped grant and receipt citation. The producer
    // obtained this full row from the authenticated period register, not SQL text.
    let request = match row.authorization.gift.commitment.command.allocation {
        babylon_practice_contract::OrganizerAllocation::Aid {
            food_quantity,
            cash_micros,
        } => format!(
            " We had set aside {food_quantity} units of food and {}.",
            dollars(cash_micros)
        ),
        _ => return Err(SemanticArchiveError::StoredPageMismatch),
    };
    ArchiveSignal::try_new(
        format!("practice-{}", hex(&row.practice.receipt_id)),
        format!("Our gift, as it stood in period {}", row.practice.period),
        format!(
            "{}\n{}{request}",
            receipt_text(&row.practice),
            aid_support_text(&evidence)
        ),
        citation(
            row.practice.actor_id,
            row.practice.period,
            row.practice.period,
            &row.practice.receipt_id,
        )?,
    )
}

/// The derived SQL projection must equal the actor-safe portion of the sealed
/// register before a runtime restart or ambiguous commit can acknowledge it.
pub(crate) fn validate_projection(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    register: &MaterialWorldRegister,
) -> Result<(), MaterialRuntimeError> {
    if register.organizer_config().is_none() {
        return Ok(());
    }
    let state = register
        .organizer_state()
        .ok_or(MaterialRuntimeError::OrganizerStorage)?;
    capture_projection(client, campaign, state.period)?.validate(register)
}

/// Exact mutable organizer projection rows, owned by the short capture snapshot.
pub(crate) struct CapturedOrganizerProjection {
    hearing_grants: Vec<Row>,
    county_grants: Vec<Row>,
    subjects: Vec<Row>,
    observations: Vec<Row>,
    receipts: Vec<Row>,
    encounters: Vec<Row>,
    encounter_grants: Vec<Row>,
    report_grants: Vec<Row>,
}

pub(crate) fn capture_projection(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    tick: u64,
) -> Result<CapturedOrganizerProjection, MaterialRuntimeError> {
    let tick = i64::try_from(tick).map_err(|_| MaterialRuntimeError::Bounds)?;
    let subjects = capture_subjects(client, campaign)?;
    let hearing_grants = client.query("SELECT subject_kind,subject_id,grant_key,granted_tick,provenance_source_id,provenance_locator FROM babylon_meta.archive_knowledge_grant_witness_v1 WHERE campaign_id=$1 AND grant_key LIKE 'hearing-%' AND granted_tick<=$2 ORDER BY granted_tick, grant_key LIMIT 3", &[campaign.as_uuid(), &tick])?;
    let county_grants = client.query("SELECT subject_kind,subject_id,grant_key,granted_tick,provenance_source_id,provenance_locator FROM babylon_meta.archive_knowledge_grant_witness_v1 WHERE campaign_id=$1 AND grant_key LIKE 'county-review-%' AND granted_tick<=$2 ORDER BY granted_tick DESC, grant_key LIMIT 1", &[campaign.as_uuid(), &tick])?;
    let observations = client.query("SELECT observation_id,actor_id,subject_id,observed_period,acquired_period,observation_bytes FROM babylon_state.organizer_observation_v1 WHERE campaign_id=$1 AND acquired_period<=$2 ORDER BY observation_id", &[campaign.as_uuid(),&tick])?;
    let receipts = client.query("SELECT receipt_id,actor_id,resolve_tick,receipt_bytes FROM babylon_state.organizer_receipt_v1 WHERE campaign_id=$1 AND resolve_tick<=$2 ORDER BY receipt_id", &[campaign.as_uuid(),&tick])?;
    let bound = i64::try_from(babylon_practice_contract::CITY_PD_MAX_ROWS + 1)
        .map_err(|_| MaterialRuntimeError::Bounds)?;
    let encounters = client.query("SELECT receipt_id,actor_id,subject_id,resolve_tick,encounter_bytes FROM babylon_state.organizer_encounter_v1 WHERE campaign_id=$1 AND resolve_tick<=$2 ORDER BY receipt_id LIMIT $3", &[campaign.as_uuid(), &tick, &bound])?;
    let encounter_grants = client.query("SELECT subject_kind,subject_id,grant_key,granted_tick,provenance_source_id,provenance_locator FROM babylon_meta.archive_knowledge_grant_witness_v1 WHERE campaign_id=$1 AND grant_key LIKE 'city-pd-%' AND granted_tick<=$2 ORDER BY grant_key LIMIT $3", &[campaign.as_uuid(), &tick, &bound])?;
    let report_grants = client.query("SELECT subject_kind,subject_id,grant_key,granted_tick,provenance_source_id,provenance_locator FROM babylon_meta.archive_knowledge_grant_witness_v1 WHERE campaign_id=$1 AND grant_key LIKE 'report-%' AND granted_tick<=$2 ORDER BY grant_key", &[campaign.as_uuid(),&tick])?;
    Ok(CapturedOrganizerProjection {
        hearing_grants,
        county_grants,
        subjects,
        observations,
        receipts,
        encounters,
        encounter_grants,
        report_grants,
    })
}

impl CapturedOrganizerProjection {
    /// The newest county session grant is the register's last session, and none exists before the
    /// first session is held.
    fn validate_county_grants(
        &self,
        register: &MaterialWorldRegister,
        controlled_actor_id: u64,
    ) -> Result<(), MaterialRuntimeError> {
        let last = register
            .county_review()
            .and_then(|county| county.state().last_session.as_ref());
        let (Some(session), [row]) = (last, self.county_grants.as_slice()) else {
            return if last.is_none() && self.county_grants.is_empty() {
                Ok(())
            } else {
                Err(MaterialRuntimeError::OrganizerStorage)
            };
        };
        let expected =
            county_session_citation(controlled_actor_id, session).map_err(archive_error)?;
        if row.get::<_, String>("subject_kind") != "organization"
            || row.get::<_, String>("subject_id") != controlled_actor_id.to_string()
            || row.get::<_, String>("grant_key") != county_session_key(session)
            || u64::try_from(row.get::<_, i64>("granted_tick")).ok() != Some(session.period)
            || row.get::<_, String>("provenance_source_id") != expected.source_id()
            || row.get::<_, String>("provenance_locator") != expected.locator()
        {
            return Err(MaterialRuntimeError::OrganizerStorage);
        }
        Ok(())
    }

    pub(crate) fn validate(
        &self,
        register: &MaterialWorldRegister,
    ) -> Result<(), MaterialRuntimeError> {
        let Some(config) = register.organizer_config() else {
            return Ok(());
        };
        let journal = register
            .organizer_journal()
            .ok_or(MaterialRuntimeError::OrganizerStorage)?;
        validate_captured_subjects(&self.subjects, config)?;
        let actor = config.controlled_actor_id.to_string();
        let expected_hearing =
            hearing_evidence(journal, register.completed_tick()).collect::<Vec<_>>();
        if self.hearing_grants.len() != expected_hearing.len() {
            return Err(MaterialRuntimeError::OrganizerStorage);
        }
        for (row, evidence) in self.hearing_grants.iter().zip(expected_hearing) {
            let expected = evidence
                .citation(config.controlled_actor_id)
                .map_err(archive_error)?;
            if row.get::<_, String>("subject_kind") != "organization"
                || row.get::<_, String>("subject_id") != actor
                || row.get::<_, String>("grant_key") != evidence.key()
                || u64::try_from(row.get::<_, i64>("granted_tick")).ok() != Some(evidence.period())
                || row.get::<_, String>("provenance_source_id") != expected.source_id()
                || row.get::<_, String>("provenance_locator") != expected.locator()
            {
                return Err(MaterialRuntimeError::OrganizerStorage);
            }
        }
        self.validate_county_grants(register, config.controlled_actor_id)?;
        let observed = &self.observations;
        let mut expected = report_rows(config, journal)
            .filter(|row| row.actor_id == config.controlled_actor_id)
            .collect::<Vec<_>>();
        expected.sort_by_key(|row| row.observation_id);
        if observed.len() != expected.len() || self.report_grants.len() != expected.len() {
            return Err(MaterialRuntimeError::OrganizerStorage);
        }
        for (row, observation) in self.report_grants.iter().zip(&expected) {
            let citation = observation_citation(observation).map_err(archive_error)?;
            if row.get::<_, String>("subject_kind") != report_subject_kind(observation).as_str()
                || row.get::<_, String>("subject_id") != observation.subject_id.to_string()
                || row.get::<_, String>("grant_key")
                    != format!("report-{}", hex(&observation.observation_id))
                || u64::try_from(row.get::<_, i64>("granted_tick")).ok()
                    != Some(observation.acquired_period)
                || row.get::<_, String>("provenance_source_id") != citation.source_id()
                || row.get::<_, String>("provenance_locator") != citation.locator()
            {
                return Err(MaterialRuntimeError::OrganizerStorage);
            }
        }
        for (row, expected) in observed.iter().zip(expected) {
            validate_observation_row(row, expected)?;
        }
        let receipts = &self.receipts;
        let mut expected = journal
            .periods
            .iter()
            .flat_map(OrganizerPeriodJournalEntries::receipts)
            .filter(|row| row.actor_id == config.controlled_actor_id)
            .collect::<Vec<_>>();
        expected.sort_by_key(|row| row.receipt_id);
        if receipts.len() != expected.len() {
            return Err(MaterialRuntimeError::OrganizerStorage);
        }
        for (row, expected) in receipts.iter().zip(expected) {
            validate_receipt_row(row, expected)?;
        }
        let mut expected = crate::organizer_runtime::encounter::projections(register)?;
        expected.sort_by_key(|value| value.receipt_id);
        if self.encounters.len() != expected.len() || self.encounter_grants.len() != expected.len()
        {
            return Err(MaterialRuntimeError::OrganizerStorage);
        }
        for (row, value) in self.encounters.iter().zip(&expected) {
            validate_encounter_row(row, value)?;
        }
        for (row, value) in self.encounter_grants.iter().zip(&expected) {
            validate_encounter_grant(row, value)?;
        }
        Ok(())
    }
}

/// What came of asking a household group for money.
const fn collection_text(outcome: OrganizerCollectionOutcome) -> &'static str {
    match outcome {
        OrganizerCollectionOutcome::Collected => "They gave all we asked for.",
        OrganizerCollectionOutcome::PartiallyCollected => "They gave part of it.",
        OrganizerCollectionOutcome::CashConsentRefused => "They said no.",
        OrganizerCollectionOutcome::ProtectedConsumptionUnmet => {
            "They couldn't get all they need themselves, so they gave nothing."
        }
        OrganizerCollectionOutcome::ProtectedServiceUnmet => {
            "They couldn't pay for all the services they need, so they gave nothing."
        }
        OrganizerCollectionOutcome::ProtectedClosingStockUnmet => {
            "They had too little put by at home, so they gave nothing."
        }
        OrganizerCollectionOutcome::DuePaymentUnmet => {
            "They had bills they couldn't pay, so they gave nothing."
        }
        OrganizerCollectionOutcome::InsufficientCash => {
            "They had no money to spare beyond what they keep."
        }
        OrganizerCollectionOutcome::InsufficientContributionTime => "They didn't have the time.",
    }
}

fn collection_signal(
    row: &OrganizerCollectionResolution,
) -> Result<ArchiveSignal, SemanticArchiveError> {
    let receipt = &row.practice;
    let text = format!(
        "{}\nWe decided to ask in period {}, and this is what came of it in period {}. We asked for {} and got {}. Asking took {} hours. {} The money pays for help we give later. Giving doesn't make anyone a member, or bind them to agree with us.",
        receipt_text(receipt),
        row.fact.admitted_period,
        row.fact.period,
        dollars(row.fact.requested_cash_micros),
        dollars(row.fact.collected_cash_micros),
        row.fact.performed_hours,
        collection_text(row.fact.outcome)
    );
    ArchiveSignal::try_new(
        format!("practice-{}", hex(&receipt.receipt_id)),
        format!("What we asked for in period {}", receipt.period),
        text,
        citation(
            receipt.actor_id,
            receipt.period,
            receipt.period,
            &receipt.receipt_id,
        )?,
    )
}

#[cfg(test)]
#[path = "organizer_stoppages_tests.rs"]
mod stoppages_tests;

#[cfg(test)]
mod projection_tests {
    use super::*;
    use crate::{ArchiveKnowledgeGrant, FogSafeArchiveRenderer};

    fn observation() -> OrganizerObservation {
        OrganizerObservation {
            observation_id: [1; 32],
            actor_id: 101,
            subject_id: 104,
            source_actor_id: 102,
            observed_period: 2,
            acquired_period: 3,
            receipt_id: Some([2; 32]),
            report: OrganizerReport::Work {
                performed_labor_hours: 0,
                output_kg: 0,
                previous_labor_hours: Some(960),
                previous_output_kg: Some(960),
            },
        }
    }

    #[test]
    fn hearing_review_signal_requires_its_own_dated_scope() {
        use babylon_practice_contract::{
            OrganizerHearingDelegation, OrganizerHearingMandate, OrganizerHearingOffer,
            OrganizerHearingOutcome, OrganizerHearingResponse, OrganizerHearingSeat,
        };
        let seat = |actor_id, label: &str| OrganizerHearingSeat {
            actor_id,
            authority_id: [u8::try_from(actor_id).expect("small fixture identity"); 16],
            label: label.into(),
            claim: "Publish the relief schedule".into(),
            delegation: OrganizerHearingDelegation {
                delegate_label: "Delegate".into(),
                authorizing_households: 1,
            },
            response: OrganizerHearingResponse::Attended,
            mandate: Some(OrganizerHearingMandate::Settle(
                OrganizerHearingOffer::JointMinutes,
            )),
        };
        let hearing = OrganizerHearingReceipt {
            county_geoid: "26163".into(),
            receipt_id: [2; 32],
            period: 2,
            review_period: 3,
            invitation_commitment_id: Some([3; 32]),
            offer: Some(OrganizerHearingOffer::JointMinutes),
            claimant: seat(2, "Claimants"),
            partner: seat(3, "Aid Partners"),
            outcome: OrganizerHearingOutcome::Settled,
            testimony: vec![],
            review_access_actor_ids: vec![2, 3],
            time_use: vec![],
        };
        let mut journal = OrganizerPeriodJournal::empty();
        let mut minutes = OrganizerPeriodJournalEntries::new(2);
        let mut review = OrganizerPeriodJournalEntries::new(3);
        review.hearing_review = Some(OrganizerHearingReview::from(&hearing));
        minutes.hearing = Some(hearing);
        journal.append(minutes).expect("minutes");
        journal.append(review).expect("review");
        let actor = 1;
        let page = |period| {
            organizer_page(
                ArchiveSubject::try_new(
                    ArchiveSubjectKind::Organization,
                    actor.to_string(),
                    "Wayne Organizing Collective".into(),
                )
                .expect("known organization"),
                &PendingArchiveReceipt::try_new(period, [1; 32]).expect("committed period"),
                hearing_evidence(&journal, period)
                    .map(|evidence| PageEvidence::Hearing(actor, evidence))
                    .collect(),
                Vec::new(),
            )
            .expect("valid Archive page")
        };
        let early = page(2);
        let late = page(3);
        let [minutes] = early.signals() else {
            panic!("expected only minutes")
        };
        let [_, review] = late.signals() else {
            panic!("expected minutes and review")
        };
        assert_ne!(minutes.grant_key(), review.grant_key());
        assert!(review.citation().locator().contains("/acquired-period/3/"));

        let scope = early.subject().page_ref();
        let grant = |key: &str, tick, citation| {
            ArchiveKnowledgeGrant::try_new(scope.clone(), key.into(), tick, citation)
                .expect("scoped grant")
        };
        let subject = grant(
            "subject",
            0,
            ArchiveCitation::try_new("captured-organizer".into(), "organization".into())
                .expect("subject citation"),
        );
        let minutes_grant = grant(minutes.grant_key(), 2, minutes.citation().clone());
        let review_grant = grant(review.grant_key(), 3, review.citation().clone());
        let before = ArchiveKnowledge::try_new(vec![subject.clone(), minutes_grant.clone()])
            .expect("minutes reader");
        let after = ArchiveKnowledge::try_new(vec![subject, minutes_grant, review_grant])
            .expect("review reader");
        let renderer = FogSafeArchiveRenderer::new().expect("Archive renderer");
        assert!(!renderer
            .render(&late, &before)
            .expect("restricted page")
            .citations()
            .contains(review.citation()));
        assert!(!renderer
            .render(&early, &after)
            .expect("historical page")
            .citations()
            .contains(review.citation()));
        assert!(renderer
            .render(&late, &after)
            .expect("earned review")
            .citations()
            .contains(review.citation()));
    }

    #[test]
    fn county_session_atom_reaches_the_page_only_through_its_grant() {
        let actor = 1;
        let config = crate::organizer_runtime::county_review_tests::sample_config();
        let record = SessionRecord {
            period: 4,
            cash_micros: 5_000_000_000_000,
            spending_limit_micros: 4_000_000_000_000,
            first_class_micros: 1_500_000_000_000,
            roll_total_micros: 20_094_200_000_000,
            relief_micros: 2_500_000_000_000,
            collective_lines: vec![],
            household_units_listed: 71_765,
            household_units_payable: 8_928,
            kept_back_units: 3,
            contact: None,
            rows: vec![],
            lines: vec![],
            claimants_roll_households: 0,
            aid_roll_households: 0,
        };
        let page = organizer_page(
            ArchiveSubject::try_new(
                ArchiveSubjectKind::Organization,
                actor.to_string(),
                "Wayne Organizing Collective".into(),
            )
            .expect("known organization"),
            &PendingArchiveReceipt::try_new(4, [1; 32]).expect("committed period"),
            vec![PageEvidence::CountySession(actor, &config, &record)],
            Vec::new(),
        )
        .expect("valid Archive page");
        let [signal] = page.signals() else {
            panic!("expected the county session signal")
        };
        assert_eq!(signal.grant_key(), county_session_key(&record));
        assert_eq!(
            signal.citation(),
            &county_session_citation(actor, &record).expect("session citation")
        );

        let scope = page.subject().page_ref();
        let grant = |key: String, tick, citation| {
            ArchiveKnowledgeGrant::try_new(scope.clone(), key, tick, citation)
                .expect("scoped grant")
        };
        let subject = grant(
            "subject".into(),
            0,
            ArchiveCitation::try_new("captured-organizer".into(), "organization".into())
                .expect("subject citation"),
        );
        let held = grant(
            county_session_key(&record),
            record.period,
            county_session_citation(actor, &record).expect("session citation"),
        );
        let without = ArchiveKnowledge::try_new(vec![subject.clone()]).expect("no session grant");
        let with = ArchiveKnowledge::try_new(vec![subject, held]).expect("session grant");
        let renderer = FogSafeArchiveRenderer::new().expect("Archive renderer");
        assert!(!renderer
            .render(&page, &without)
            .expect("page without the grant")
            .citations()
            .contains(signal.citation()));
        assert!(renderer
            .render(&page, &with)
            .expect("page with the grant")
            .citations()
            .contains(signal.citation()));
    }

    #[test]
    fn scoped_archive_bounds_partner_revisions_and_retains_earlier_acquisition() {
        use crate::runtime_session::OrganizerSnapshot;
        let captured: OrganizerSnapshot = serde_json::from_str(include_str!(
            "../tests/fixtures/national_organizer_pending_v20.json"
        ))
        .expect("real national topics");
        let partner = &captured.view.aid_partners[0];
        let observations: Vec<_> = captured
            .view
            .observations
            .iter()
            .filter(|r| r.subject_id == partner.actor_id)
            .collect();
        let seed = observations
            .iter()
            .find(|r| r.acquired_period == 0)
            .expect("opening");
        let mut rows = vec![(**seed).clone()];
        for period in 1..=86 {
            for (i, report) in observations
                .iter()
                .filter(|r| r.acquired_period == 1)
                .enumerate()
            {
                let mut row = (**report).clone();
                row.observed_period = period;
                row.acquired_period = period;
                row.observation_id[..8].copy_from_slice(&period.to_be_bytes());
                row.observation_id[8] = u8::try_from(i).expect("bounded topics");
                rows.push(row);
            }
        }
        assert_eq!(rows.len(), 259);
        let revision = |period| {
            let subject = ArchiveSubject::try_new(
                ArchiveSubjectKind::Organization,
                partner.actor_id.to_string(),
                partner.label.clone(),
            )
            .expect("known partner");
            let receipt =
                PendingArchiveReceipt::try_new(period, [1; 32]).expect("committed boundary");
            organizer_page(
                subject,
                &receipt,
                rows.iter().map(PageEvidence::Report).collect(),
                Vec::new(),
            )
            .expect("bounded partner publication")
        };
        let earlier = revision(85);
        let later = revision(86);
        assert_eq!((earlier.signals().len(), later.signals().len()), (256, 256));
        let early_id = observation_signal(&rows[1]).expect("early signal");
        let future_id = observation_signal(rows.last().expect("future row")).expect("later signal");
        assert!(earlier.signals().contains(&early_id));
        assert!(!earlier.signals().contains(&future_id));
        assert!(!later.signals().contains(&early_id));
        assert!(later.signals().contains(&future_id));
        let page = earlier.subject().page_ref();
        let grant = |key: &str, tick, citation: ArchiveCitation| {
            ArchiveKnowledgeGrant::try_new(page.clone(), key.into(), tick, citation)
                .expect("exact grant")
        };
        let knowledge = ArchiveKnowledge::try_new(vec![
            grant(
                "subject",
                0,
                ArchiveCitation::try_new(
                    "captured-organizer".into(),
                    "disclosed-organization".into(),
                )
                .expect("identity citation"),
            ),
            grant(early_id.grant_key(), 1, early_id.citation().clone()),
        ])
        .expect("historical knowledge");
        let renderer = FogSafeArchiveRenderer::new().expect("Archive renderer");
        let historical = renderer
            .render(&revision(rows[1].acquired_period), &knowledge)
            .expect("earned earlier revision");
        assert!(historical.citations().contains(early_id.citation()));
        assert!(!historical.citations().contains(future_id.citation()));
        let current = renderer
            .render(&later, &knowledge)
            .expect("same restricted reader");
        assert!(!current.citations().contains(future_id.citation()));
        assert!(!current.citations().contains(early_id.citation()));
    }

    #[test]
    fn scoped_archive_records_cash_disposition_and_loss_on_the_actual_support_signal() {
        use crate::organizer_aid_fixture as fixture;
        use babylon_practice_contract::{OrganizerAidCashStatus, OrganizerAllocation};
        let config = fixture::config();
        let session = fixture::authored_session(
            crate::michigan_dynamic_hex_foundation().expect("foundation"),
            config,
            false,
            false,
        );
        let command = fixture::commitment_with_allocation(
            &session,
            OrganizerChoice::LocalAid,
            OrganizerAllocation::Aid {
                food_quantity: 1,
                cash_micros: 3,
            },
        );
        let candidate = fixture::prepare(&session, Some(&command));
        let mut row = candidate
            .material()
            .register()
            .organizer_journal()
            .expect("journal")
            .latest()
            .expect("dated entry")
            .aid_receipts[0]
            .clone();
        row.support.material_postings.payer_cash_granted_micros = 0;
        row.support.cash_status = OrganizerAidCashStatus::Unfunded;
        let unfunded = aid_signal(&row).expect("unfunded signal");
        row.support.cash_status = OrganizerAidCashStatus::ReceivingRefused;
        let refused = aid_signal(&row).expect("refused signal");
        assert!(unfunded
            .value()
            .contains("We didn't have the money when it was due."));
        assert!(refused.value().contains("They turned the money away."));
        assert_ne!(unfunded.value(), refused.value());
        row.support.material_postings.lost_quantity = 1;
        let lost = aid_signal(&row).expect("positive freight loss");
        assert!(lost.value().contains("1 were lost on the way"));
        assert!(!refused.value().contains("household_consumed_quantity"));
    }

    #[test]
    fn aid_evidence_preserves_original_dates_and_distinguishes_support_from_consumption() {
        let status = OrganizerFoodDelivery::Granted {
            granted_quantity: 2,
        };
        let material_postings = OrganizerAidMaterialPostings {
            dispatched_quantity: 0,
            fulfillment_hours: 0,
            payer_cash_granted_micros: 6_000_000,
            lost_quantity: 0,
        };
        let mut evidence = AidSupportEvidence {
            admission: 0,
            dispatch: 1,
            resolution: 3,
            status,
            cash_status: OrganizerAidCashStatus::Granted,
            material_postings: &material_postings,
        };
        let text = aid_support_text(&evidence);
        assert!(text.contains("We decided on it in period 0, it left in period 1"));
        assert!(text.contains("this is how it stood in period 3"));
        assert!(text.contains("In period 3, 0 units of food left us"));
        assert!(text.contains("our households gave 0 hours to send them"));
        assert!(text.contains("We paid them $6.00."));
        assert!(text.contains("2 units of food reached them"));
        assert!(!text.contains("recipient total consumption"));
        assert!(text.contains("Whether to take part is their own choice"));
        assert!(text.contains("doesn't show whether they ate more"));
        let waiting = OrganizerFoodDelivery::AwaitingDelivery;
        let empty_postings = OrganizerAidMaterialPostings {
            dispatched_quantity: 0,
            fulfillment_hours: 0,
            payer_cash_granted_micros: 0,
            lost_quantity: 0,
        };
        evidence.material_postings = &empty_postings;
        evidence.status = waiting;
        let text = aid_support_text(&evidence);
        assert!(text.contains("still on its way"));
        assert!(text.contains("We paid them $0.00."));
        assert!(!text.contains("reached them. Whether"));
        let failed = OrganizerFoodDelivery::TerminalFailure;
        evidence.status = failed;
        let text = aid_support_text(&evidence);
        assert!(text.contains("No food reached them, and none is on its way."));
        assert!(!text.contains("no support was granted"));
        assert!(text.contains("our households gave 0 hours"));
        assert!(text.contains("We paid them $0.00."));
        assert!(!text.contains("still on its way"));
        let cash_only = OrganizerAidMaterialPostings {
            payer_cash_granted_micros: 6_000_000,
            ..empty_postings
        };
        evidence.material_postings = &cash_only;
        let text = aid_support_text(&evidence);
        assert!(text.contains("No food reached them"));
        assert!(text.contains("We paid them $6.00."));
        assert!(!text.contains("no support was granted"));
    }

    #[test]
    fn missing_report_does_not_attribute_withholding_to_a_participating_partner() {
        let mut receipt = OrganizerReceipt {
            receipt_id: [2; 32],
            commitment_id: Some([3; 32]),
            actor_id: 101,
            period: 1,
            choice: OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
            standing_work: false,
            outcome: OrganizerOutcome::EvidenceWithheld,
            hours_spent: 12,
            partner_actor_id: Some(102),
            partner_response: OrganizerPartnerResponse::Participated,
            observation_ids: vec![],
            contact_product_id: None,
            time_use: vec![],
        };
        let signal = practice_signal(&receipt)
            .expect("the fixture call `practice_signal` succeeds for the authored inputs");
        let text = signal.value();
        assert!(text.contains("Period 1: Asked about the hours worked and what was made"));
        assert!(text.contains("What came of it: We got no report"));
        assert!(text.contains("Their answer: they took part"));
        assert!(text.contains("Time spent: 12 organizer-hours"));
        assert!(text.contains("Where it came from: a plan of ours"));
        assert!(!text.contains("withheld"));
        receipt.standing_work = true;
        receipt.commitment_id = None;
        receipt.choice = OrganizerChoice::Hold;
        receipt.outcome = OrganizerOutcome::ContactCompleted;
        receipt.hours_spent = 8;
        let signal = practice_signal(&receipt)
            .expect("the fixture call `practice_signal` succeeds for the authored inputs");
        let text = signal.value();
        assert!(text.contains("Period 1: Kept our routine"));
        assert!(text.contains("What came of it: We met"));
        assert!(text.contains("Where it came from: our routine"));

        receipt.commitment_id = Some([3; 32]);
        receipt.standing_work = false;
        receipt.choice = OrganizerChoice::PauseStanding;
        receipt.outcome = OrganizerOutcome::StandingPaused;
        receipt.hours_spent = 0;
        receipt.partner_response = OrganizerPartnerResponse::NotRequested;
        let signal = practice_signal(&receipt)
            .expect("the fixture call `practice_signal` succeeds for the authored inputs");
        let text = signal.value();
        assert!(text.contains("Period 1: Paused our neighborhood visits"));
        assert!(text.contains("What came of it: Our visits are paused"));
        assert!(text.contains("Their answer: we didn't ask for one"));

        receipt.standing_work = true;
        receipt.choice = OrganizerChoice::ResumeStanding;
        receipt.outcome = OrganizerOutcome::ContactUncompleted;
        receipt.hours_spent = 8;
        receipt.partner_response = OrganizerPartnerResponse::Refused;
        let signal = practice_signal(&receipt)
            .expect("the fixture call `practice_signal` succeeds for the authored inputs");
        let text = signal.value();
        assert!(text.contains("Period 1: Took up our neighborhood visits again"));
        assert!(text.contains("Where it came from: a plan of ours for our routine"));
        assert!(text.contains("What came of it: We didn't get to meet"));
        assert!(text.contains("Their answer: they said no"));
        assert!(!text.contains("What came of it: Our visits go on again"));
    }

    #[test]
    fn observation_projection_refuses_changed_keys_subject_or_periods_with_unchanged_bytes() {
        let expected = observation();
        let bytes =
            serde_json::to_vec(&expected).expect("the value serializes to canonical JSON bytes");
        assert!(
            validate_observation_columns(&expected, &[1; 32], "101", "104", (2, 3), &bytes).is_ok()
        );
        for (key, actor, subject, periods) in [
            ([9; 32], "101", "104", (2, 3)),
            ([1; 32], "102", "104", (2, 3)),
            ([1; 32], "101", "105", (2, 3)),
            ([1; 32], "101", "104", (1, 3)),
            ([1; 32], "101", "104", (2, 2)),
        ] {
            assert!(matches!(
                validate_observation_columns(&expected, &key, actor, subject, periods, &bytes),
                Err(MaterialRuntimeError::OrganizerStorage)
            ));
        }
        let mut malformed = bytes;
        malformed.push(b' ');
        assert!(matches!(
            validate_observation_columns(&expected, &[1; 32], "101", "104", (2, 3), &malformed),
            Err(MaterialRuntimeError::OrganizerStorage)
        ));
    }

    #[test]
    fn receipt_projection_refuses_changed_key_actor_or_period_with_unchanged_bytes() {
        let expected = OrganizerReceipt {
            receipt_id: [2; 32],
            commitment_id: Some([3; 32]),
            actor_id: 101,
            period: 3,
            choice: OrganizerChoice::PauseStanding,
            standing_work: false,
            outcome: OrganizerOutcome::StandingPaused,
            hours_spent: 0,
            partner_actor_id: None,
            partner_response: OrganizerPartnerResponse::NotRequested,
            observation_ids: vec![],
            contact_product_id: None,
            time_use: vec![],
        };
        let bytes =
            serde_json::to_vec(&expected).expect("the value serializes to canonical JSON bytes");
        assert!(validate_receipt_columns(&expected, &[2; 32], "101", 3, &bytes).is_ok());
        for (key, actor, period) in [
            ([9; 32], "101", 3),
            ([2; 32], "102", 3),
            ([2; 32], "101", 2),
        ] {
            assert!(matches!(
                validate_receipt_columns(&expected, &key, actor, period, &bytes),
                Err(MaterialRuntimeError::OrganizerStorage)
            ));
        }
        let mut malformed = bytes;
        malformed.push(b' ');
        assert!(matches!(
            validate_receipt_columns(&expected, &[2; 32], "101", 3, &malformed),
            Err(MaterialRuntimeError::OrganizerStorage)
        ));
    }
}
