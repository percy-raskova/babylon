//! Rebuild the venue's source tokens when a saved campaign opens.
use babylon_material_circuit::MaterialCircuitState;
use babylon_practice_contract::{
    OrganizerConfig, OrganizerPeriodJournalEntries, OrganizerState, PublicVenueRecord,
    PublicVenueRecordKind,
};
use babylon_tick::material_replay::IdentifiedMaterialTick;
use babylon_tick::material_world::MaterialWorldRegister;
use babylon_tick::public_venue::{self, AdmittedPublicVenueSource, PublicVenueSourceProof};
use postgres::GenericClient;

use super::{CampaignId, MaterialRuntimeError, StoredTickReadSource};
use crate::stored_tick::StoredTickRelation;

fn invalid() -> MaterialRuntimeError {
    MaterialRuntimeError::InvalidCheckpoint
}

/// The tokens of the records that the register of the proved last period, `tail`, holds.
///
/// The initial notice is proved from the policy, and a record of the last period from that period's own
/// organizer and books. An older record stands on the register itself: its digest gives the world hash of the
/// proved identity, and that identity ends an unbroken chain from the foundation. No old period is read, so
/// the time to open does not grow with the periods played (ADR388).
pub(super) fn reconstruct_sources(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    current: &MaterialWorldRegister,
    tail: &IdentifiedMaterialTick,
) -> Result<Vec<AdmittedPublicVenueSource>, MaterialRuntimeError> {
    admit_identity_chain(client, campaign, tail)?;
    let Some(history) = current.public_venue() else {
        return Ok(Vec::new());
    };
    let mut sources = Vec::new();
    for record in &history.records {
        let proof = if record.kind == PublicVenueRecordKind::AuthoredInitialNotice {
            PublicVenueSourceProof::InitialNotice
        } else if record.kind.organizer_receipt_id().is_none() {
            // City PD's own visits are no source for it to read.
            continue;
        } else if record.period == tail.resolve_tick() {
            let entries = current
                .organizer_journal()
                .and_then(|journal| {
                    journal
                        .periods
                        .iter()
                        .find(|entries| entries.period == record.period)
                })
                .ok_or_else(invalid)?;
            committed_proof(
                current.organizer_config().ok_or_else(invalid)?,
                current.organizer_state().ok_or_else(invalid)?,
                entries,
                current.state(),
                record,
            )?
        } else {
            PublicVenueSourceProof::CommittedRegister { record }
        };
        sources
            .push(public_venue::admit_public_venue_source(history, proof).map_err(|_| invalid())?);
    }
    Ok(sources)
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
        PublicVenueRecordKind::StreetFight { .. } => PublicVenueSourceProof::CommittedStreetFight {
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

/// Refuse unless the identities of every period reach the authenticated `tail`, each one's result world the
/// next one's prior world. The tail's own admission proved its whole envelope, so the chain proves every world
/// before it.
fn admit_identity_chain(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    tail: &IdentifiedMaterialTick,
) -> Result<(), MaterialRuntimeError> {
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
    Ok(())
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
