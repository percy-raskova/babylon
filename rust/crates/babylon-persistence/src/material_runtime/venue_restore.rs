//! Reconstruct transient venue capabilities from authenticated original commits.
use std::collections::BTreeSet;

use babylon_material_circuit::{AgencyAttendanceOutcome, MaterialCircuitState};
use babylon_practice_contract::{
    CityPdCase, CityPdConfig, CityPdDecision, CityPdIntent, OrganizerConfig,
    OrganizerPeriodJournalEntries, OrganizerState, PublicVenueHistory, PublicVenueRecord,
    PublicVenueRecordKind,
};
use babylon_tick::material_replay::IdentifiedMaterialTick;
use babylon_tick::material_world::{
    CityPdAttempt, DecodedCityPdAttemptEvidence, MaterialWorldRegister,
};
use babylon_tick::public_venue::{self, AdmittedPublicVenueSource, PublicVenueSourceProof};
use postgres::GenericClient;

use super::runtime::CommittedVenuePeriod;
use super::{
    CampaignId, CapturedVenuePeriod, MaterialReadAuthority, MaterialRuntimeError,
    StoredTickReadSource,
};
use crate::material_storage::{self, LookupAnchor};
use crate::stored_tick::StoredTickRelation;

fn invalid() -> MaterialRuntimeError {
    MaterialRuntimeError::InvalidCheckpoint
}

/// The current register supplies only period hints. The register and the receipts of every selected
/// original period are proved against its marked identity, on the chain that ends at the tail.
pub(super) fn reconstruct_sources(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    opening: &MaterialWorldRegister,
    current: &MaterialWorldRegister,
    tail: &IdentifiedMaterialTick,
    authority: MaterialReadAuthority<'_, '_>,
    expected_chain: [u8; 32],
) -> Result<Vec<AdmittedPublicVenueSource>, MaterialRuntimeError> {
    let Some(history) = current.public_venue() else {
        return Ok(Vec::new());
    };
    let notice =
        public_venue::admit_public_venue_source(history, PublicVenueSourceProof::InitialNotice)
            .map_err(|_| invalid())?;
    let mut evidence = Reconstruction {
        opening,
        current,
        history,
        sources: vec![notice],
        verified_visits: BTreeSet::new(),
        prior: None,
    };
    let periods = referenced_periods(current, history)?;
    if periods.is_empty() {
        return Ok(evidence.sources);
    }
    let rows = super::capture_material_lookup(
        client,
        StoredTickReadSource::Runtime,
        campaign,
        current.completed_tick(),
    )?;
    let identities = read_identity_chain(client, campaign, tail)?;
    let mut expected = 1_u64;
    let mut chain = material_storage::initial_lookup_chain(authority.opening)?;
    for row in rows {
        if u64::try_from(row.try_get::<_, i64>(0)?).ok() != Some(expected) {
            return Err(invalid());
        }
        let lookup = material_storage::read_period_lookup(
            authority.opening,
            expected,
            row.try_get(1)?,
            LookupAnchor::Previous(chain),
        )?;
        chain = lookup.chain;
        if periods.contains(&expected) {
            let identity = usize::try_from(expected - 1)
                .ok()
                .and_then(|at| identities.get(at))
                .ok_or_else(invalid)?;
            let original = CapturedVenuePeriod::capture(client, campaign, expected)?
                .admit(identity, authority, &lookup)?;
            evidence.admit_period(original, expected)?;
        }
        expected = expected
            .checked_add(1)
            .ok_or(MaterialRuntimeError::Bounds)?;
    }
    if expected
        != current
            .completed_tick()
            .checked_add(1)
            .ok_or(MaterialRuntimeError::Bounds)?
        || chain != expected_chain
        || history
            .records
            .iter()
            .filter(|record| matches!(record.kind, PublicVenueRecordKind::PaidVisit { .. }))
            .any(|record| !evidence.verified_visits.contains(&record.source_id))
    {
        return Err(invalid());
    }
    Ok(evidence.sources)
}

fn referenced_periods(
    current: &MaterialWorldRegister,
    history: &PublicVenueHistory,
) -> Result<BTreeSet<u64>, MaterialRuntimeError> {
    let mut periods = BTreeSet::new();
    for record in &history.records {
        if record.kind.organizer_receipt_id().is_some()
            || matches!(record.kind, PublicVenueRecordKind::PaidVisit { .. })
        {
            if record.period == 0 || record.period > current.completed_tick() {
                return Err(invalid());
            }
            periods.insert(record.period);
        }
    }
    if let Some(pd) = current.city_pd() {
        for attempt in &pd.attempts {
            let period = attempt.receipt.resolve_period;
            if period == 0 || period > current.completed_tick() {
                return Err(invalid());
            }
            periods.insert(period);
            if period > 1 {
                periods.insert(period - 1);
            }
        }
    }
    Ok(periods)
}

struct Reconstruction<'a> {
    opening: &'a MaterialWorldRegister,
    current: &'a MaterialWorldRegister,
    history: &'a PublicVenueHistory,
    sources: Vec<AdmittedPublicVenueSource>,
    verified_visits: BTreeSet<[u8; 32]>,
    prior: Option<(u64, DecodedCityPdAttemptEvidence)>,
}

impl Reconstruction<'_> {
    fn admit_period(
        &mut self,
        original: CommittedVenuePeriod,
        period: u64,
    ) -> Result<(), MaterialRuntimeError> {
        self.admit_contacts(&original, period)?;
        self.validate_attempts(&original, period)?;
        self.prior = original.city_pd.map(|pd| (period, pd));
        Ok(())
    }

    fn admit_contacts(
        &mut self,
        original: &CommittedVenuePeriod,
        period: u64,
    ) -> Result<(), MaterialRuntimeError> {
        let original_history = original
            .material_organizer
            .public_venue
            .as_ref()
            .ok_or_else(invalid)?;
        if original_history
            .records
            .iter()
            .any(|record| !self.history.records.contains(record))
        {
            return Err(invalid());
        }
        for record in self.history.records.iter().filter(|record| {
            record.period == period && record.kind.organizer_receipt_id().is_some()
        }) {
            if !original_history.records.contains(record) {
                return Err(invalid());
            }
            let (config, organizer, journal) = original
                .material_organizer
                .organizer
                .as_ref()
                .ok_or_else(invalid)?;
            let entries = journal
                .periods
                .iter()
                .find(|entries| entries.period == period)
                .ok_or_else(invalid)?;
            let closed = &original.material_organizer.material;
            let proof = committed_proof(config, organizer, entries, closed, record)?;
            let token = public_venue::admit_public_venue_source(self.history, proof)
                .map_err(|_| invalid())?;
            self.sources.push(token);
        }
        if original_history
            .records
            .iter()
            .filter(|record| {
                record.kind == PublicVenueRecordKind::AuthoredInitialNotice
                    || record.kind.organizer_receipt_id().is_some()
            })
            .count()
            != self.sources.len()
            || self
                .sources
                .iter()
                .any(|source| !original_history.records.contains(source.record()))
        {
            return Err(invalid());
        }
        Ok(())
    }

    fn validate_attempts(
        &mut self,
        original: &CommittedVenuePeriod,
        period: u64,
    ) -> Result<(), MaterialRuntimeError> {
        let Some(pd) = self.current.city_pd() else {
            return Ok(());
        };
        for attempt in pd
            .attempts
            .iter()
            .filter(|attempt| attempt.receipt.resolve_period == period)
        {
            let old = original.city_pd.as_ref().ok_or_else(invalid)?;
            if old
                .attempts
                .iter()
                .filter(|candidate| *candidate == attempt)
                .count()
                != 1
            {
                return Err(invalid());
            }
            let (decision, cases) = if period == 1 {
                let pd = self.opening.city_pd().ok_or_else(invalid)?;
                (
                    pd.state.last_decision.as_ref().ok_or_else(invalid)?,
                    &pd.state.cases,
                )
            } else {
                let (_, pd) = self
                    .prior
                    .as_ref()
                    .filter(|(previous, _)| *previous == period - 1)
                    .ok_or_else(invalid)?;
                (&pd.last_decision, &pd.cases)
            };
            if decision != &attempt.decision {
                return Err(invalid());
            }
            let CityPdDecision::Selected(intent) = &decision.decision else {
                return Err(invalid());
            };
            if !cases.iter().any(|case| case.case_id == intent.case_id) {
                return Err(invalid());
            }
            if attempt.funding.outcome == AgencyAttendanceOutcome::Paid {
                let source = validate_paid(
                    self.history,
                    original,
                    cases,
                    intent,
                    attempt,
                    &pd.config,
                    &self.sources,
                )?;
                if !self.verified_visits.insert(source) {
                    return Err(invalid());
                }
            } else {
                babylon_tick::material_world::validate_committed_nonpaid(
                    &attempt.funding,
                    &original.receipt_bytes,
                )
                .map_err(|_| invalid())?;
            }
        }
        Ok(())
    }
}

fn validate_paid(
    history: &PublicVenueHistory,
    original: &CommittedVenuePeriod,
    cases: &[CityPdCase],
    intent: &CityPdIntent,
    attempt: &CityPdAttempt,
    config: &CityPdConfig,
    sources: &[AdmittedPublicVenueSource],
) -> Result<[u8; 32], MaterialRuntimeError> {
    let old = original.city_pd.as_ref().ok_or_else(invalid)?;
    let original_history = original
        .material_organizer
        .public_venue
        .as_ref()
        .ok_or_else(invalid)?;
    let case = cases
        .iter()
        .find(|case| case.case_id == intent.case_id)
        .ok_or_else(invalid)?;
    let paid = public_venue::publish_paid_visit(
        &history.policy,
        config,
        intent,
        case,
        &attempt.funding,
        &original.receipt_bytes,
    )
    .map_err(|_| invalid())?;
    if !original_history.records.contains(paid.record())
        || attempt.receipt.shift_receipt_id != Some(paid.shift_evidence_id())
        || attempt.receipt.payment_receipt_id != Some(paid.payment_evidence_id())
        || attempt.receipt.player_witness_evidence_id
            != public_venue::read_public_visit(
                original_history,
                history.policy.controlled_actor_id,
                &paid,
            )
            .map_err(|_| invalid())?
        || !history.records.contains(paid.record())
    {
        return Err(invalid());
    }
    let acquired =
        public_venue::read_public_venue_sources(original_history, config.actor_id, &paid, sources)
            .map_err(|_| invalid())?;
    let newly: Vec<_> = acquired
        .iter()
        .filter(|source| {
            !cases
                .iter()
                .any(|case| case.source_id == source.record.source_id)
        })
        .collect();
    let ids: Vec<_> = newly.iter().map(|source| source.record.source_id).collect();
    if ids != attempt.receipt.acquired_public_fact_ids {
        return Err(invalid());
    }
    for source in newly {
        if !old.cases.iter().any(|case| {
            case.source_id == source.record.source_id
                && case.case_source_witness_id == Some(source.witness_id)
        }) {
            return Err(invalid());
        }
    }
    Ok(paid.record().source_id)
}

/// The cold proof that admits `record`, an organizer's act of a committed period, from that
/// period's original evidence.
fn committed_proof<'a>(
    config: &'a OrganizerConfig,
    organizer: &'a OrganizerState,
    entries: &'a OrganizerPeriodJournalEntries,
    closed: &'a MaterialCircuitState,
    record: &'a PublicVenueRecord,
) -> Result<PublicVenueSourceProof<'a>, MaterialRuntimeError> {
    Ok(match record.kind {
        PublicVenueRecordKind::AgitationHeld { .. } => PublicVenueSourceProof::CommittedAgitation {
            config,
            organizer,
            entries,
            closed,
            record,
        },
        PublicVenueRecordKind::StrikeCalled { .. } => PublicVenueSourceProof::CommittedStrikeCall {
            config,
            organizer,
            entries,
            closed,
            record,
        },
        PublicVenueRecordKind::ContactCompleted { .. } => {
            PublicVenueSourceProof::CommittedContact {
                config,
                organizer,
                entries,
                closed,
                record,
            }
        }
        PublicVenueRecordKind::WorkplaceContactMade { .. } => {
            PublicVenueSourceProof::CommittedWorkplaceContact {
                config,
                organizer,
                entries,
                closed,
                record,
            }
        }
        PublicVenueRecordKind::MemberContactsMade { .. } => {
            PublicVenueSourceProof::CommittedMemberContacts {
                config,
                organizer,
                entries,
                closed,
                record,
            }
        }
        PublicVenueRecordKind::CandidacyFiled { .. } => {
            PublicVenueSourceProof::CommittedCandidacy {
                config,
                organizer,
                entries,
                closed,
                record,
            }
        }
        PublicVenueRecordKind::CanvassMade { .. } => PublicVenueSourceProof::CommittedCanvass {
            config,
            organizer,
            entries,
            closed,
            record,
        },
        PublicVenueRecordKind::AuthoredInitialNotice | PublicVenueRecordKind::PaidVisit { .. } => {
            return Err(invalid())
        }
    })
}

/// The identities of every period through the authenticated `tail`, each one's result world the next one's
/// prior world. The tail's own admission proved its whole envelope, so the chain proves every world before it.
fn read_identity_chain(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    tail: &IdentifiedMaterialTick,
) -> Result<Vec<IdentifiedMaterialTick>, MaterialRuntimeError> {
    let last = i64::try_from(tail.resolve_tick()).map_err(|_| MaterialRuntimeError::Bounds)?;
    let rows = client.query(
        &format!(
            "SELECT identity_bytes FROM {} WHERE campaign_id=$1::uuid AND resolve_tick>=1
             AND resolve_tick<=$2 ORDER BY resolve_tick",
            StoredTickReadSource::Runtime.relation(StoredTickRelation::MaterialTick)
        ),
        &[campaign.as_uuid(), &last],
    )?;
    let chain = rows
        .iter()
        .map(|row| {
            Ok(IdentifiedMaterialTick::decode(
                &row.try_get::<_, Vec<u8>>(0)?,
            )?)
        })
        .collect::<Result<Vec<_>, MaterialRuntimeError>>()?;
    if !chain_reaches(&chain, tail) {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    Ok(chain)
}

/// Whether `chain` holds each period from the first through `tail` once, in order, on one foundation, each
/// opening on the world the one before it closed on.
fn chain_reaches(chain: &[IdentifiedMaterialTick], tail: &IdentifiedMaterialTick) -> bool {
    chain.last() == Some(tail)
        && chain.iter().zip(1_u64..).all(|(tick, period)| {
            tick.resolve_tick() == period && tick.foundation_digest() == tail.foundation_digest()
        })
        && chain
            .windows(2)
            .all(|pair| pair[1].prior_world_hash() == pair[0].result_world_hash())
}

#[cfg(test)]
mod tests {
    use babylon_tick::material_replay::{IdentifiedMaterialTick, TICK_IDENTITY_BYTES};

    /// The identity of `period`, opening on world `prior` and closing on world `result`.
    fn identity(period: u64, prior: u8, result: u8) -> IdentifiedMaterialTick {
        let mut bytes = b"babylon.material-tick-content.v3\0".to_vec();
        bytes.extend(3_u32.to_be_bytes());
        bytes.extend(period.to_be_bytes());
        for digest in [1, 2, 3, 4, prior, result, 5] {
            bytes.extend([digest; 32]);
        }
        assert_eq!(bytes.len(), TICK_IDENTITY_BYTES);
        IdentifiedMaterialTick::decode(&bytes).expect("a well-formed identity")
    }

    #[test]
    fn a_chain_reaches_the_tail_only_whole_in_order_and_world_to_world() {
        let whole = [
            identity(1, 10, 11),
            identity(2, 11, 12),
            identity(3, 12, 13),
        ];
        let [first, second, tail] = whole;
        assert!(super::chain_reaches(&whole, &tail));
        for (broken, why) in [
            (vec![], "no periods"),
            (vec![first, second], "short of the tail"),
            (vec![second, tail], "without the first period"),
            (vec![first, tail], "a period missing"),
            (
                vec![first, identity(2, 11, 99), tail],
                "a period that closed on another world",
            ),
            (
                vec![identity(1, 10, 99), second, tail],
                "a first period of another game",
            ),
        ] {
            assert!(!super::chain_reaches(&broken, &tail), "{why}");
        }
    }
}
