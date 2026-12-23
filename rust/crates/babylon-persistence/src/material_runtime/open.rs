//! Capture one consistent Open snapshot; reconstruct only after its transaction ends.

use super::{
    capture_identity, material_storage, runtime_checkpoint, CampaignId, CapturedMaterialFoundation,
    Config, DurableMaterialRuntime, FoundationReadSource, HypergraphStore, IdentifiedMaterialTick,
    MaterialComponentIdentity, MaterialEnvelopeRead, MaterialReadAuthority, MaterialReplaySession,
    MaterialRuntimeError, MaterialRuntimeFoundation, NoTls, StoredMaterialTick,
    StoredTickReadSource,
};
use crate::history_checkpoint;
use crate::history_checkpoint::HistoryCheckpoint;
use crate::production_projection::history::OrderHistory;
use babylon_tick::public_venue::AdmittedPublicVenueSource;
use material_storage::Error;
use material_storage::OpeningRegister;
use postgres::Client;
use postgres::IsolationLevel;
use postgres::Row;
use postgres::Transaction;
use runtime_checkpoint::CapturedRuntimeCheckpoint;

struct CapturedOpen {
    tick: u64,
    /// The player chose to keep playing past the final period, read in the tail's snapshot.
    continued: bool,
    marker: Option<Row>,
    checkpoint: Option<CapturedRuntimeCheckpoint>,
    history: Option<Vec<u8>>,
}

impl CapturedOpen {
    fn capture(
        transaction: &mut Transaction<'_>,
        campaign: CampaignId,
    ) -> Result<Self, MaterialRuntimeError> {
        let tick = super::read_tail_tick(transaction, campaign)?;
        let continued = super::runtime::read_continued(transaction, campaign)?;
        let marker = if tick == 0 {
            None
        } else {
            super::capture_marker(
                transaction,
                StoredTickReadSource::Runtime,
                campaign,
                i64::try_from(tick).map_err(|_| MaterialRuntimeError::Bounds)?,
            )?
        };
        let (checkpoint, history) = if tick == 0 {
            (None, None)
        } else {
            let tick_sql = i64::try_from(tick).map_err(|_| MaterialRuntimeError::Bounds)?;
            let history = transaction
                .query_opt(
                    "SELECT checkpoint_bytes FROM babylon_state.history_checkpoint_v1 \
                     WHERE campaign_id=$1::uuid AND resolve_tick=$2",
                    &[campaign.as_uuid(), &tick_sql],
                )?
                .map(|row| row.try_get::<_, Vec<u8>>(0))
                .transpose()?;
            (
                Some(CapturedRuntimeCheckpoint::capture(
                    transaction,
                    campaign,
                    tick,
                )?),
                history,
            )
        };
        Ok(Self {
            tick,
            continued,
            marker,
            checkpoint,
            history,
        })
    }
}

pub(super) fn restore<C>(
    config: &Config,
    campaign: CampaignId,
    capture: impl FnOnce(
        &mut Transaction<'_>,
    ) -> Result<(CapturedMaterialFoundation, C), MaterialRuntimeError>,
    admit: impl FnOnce(
        CapturedMaterialFoundation,
        C,
    ) -> Result<MaterialRuntimeFoundation, MaterialRuntimeError>,
) -> Result<DurableMaterialRuntime, MaterialRuntimeError> {
    let bounded = super::bounded_material_writer_config(config)?;
    let mut client = bounded.connect(NoTls)?;
    super::verify_runtime_schema_client(&mut client)?;
    let mut transaction = client
        .build_transaction()
        .isolation_level(IsolationLevel::RepeatableRead)
        .read_only(true)
        .start()?;
    let (captured_foundation, policy) = capture(&mut transaction)?;
    let captured = CapturedOpen::capture(&mut transaction, campaign)?;
    transaction.commit()?;
    // This is a freshness witness over actual captured components, not a
    // substitute for the complete existing foundation or checkpoint admission.
    let fingerprint = captured_foundation.capture_fingerprint()?;
    let foundation = admit(captured_foundation, policy)?;
    if foundation
        .register
        .organizer_config()
        .is_some_and(|organizer| organizer.campaign_id != *campaign.canonical_bytes())
    {
        return Err(MaterialRuntimeError::FoundationMismatch);
    }
    let digest = foundation.digest();
    let lookup = OpeningRegister::from_opening(&foundation.register).map_err(Error::State)?;
    let initial_lookup_chain = material_storage::initial_lookup_chain(&lookup)?;
    let stored = if let Some(checkpoint) = captured.checkpoint {
        let scope = foundation.graph.stable_resolver().scenario_scope();
        let components = MaterialComponentIdentity::from_foundation(&foundation.graph_foundation);
        Some(checkpoint.admit(
            MaterialReadAuthority::cold(
                scope,
                digest,
                &components,
                &lookup,
                foundation.material_catalog(),
                foundation.graph.stable_resolver(),
            ),
            MaterialEnvelopeRead::CanonicalBytes,
        )?)
    } else {
        None
    };
    let sources = stored
        .as_ref()
        .map(|stored| {
            reconstruct_sources(
                &mut client,
                campaign,
                captured.tick,
                &foundation,
                &lookup,
                stored,
            )
        })
        .transpose()?;
    let history = restore_history(
        &foundation,
        captured.tick,
        captured.history,
        stored.as_ref(),
    )?;
    let tail_envelope_digest = stored.as_ref().map(|tick| tick.envelope.digest());
    // The restored tail's own receipts: the fund's figures of the period that closed survive a reopening.
    let closed_fund = stored.as_ref().map(|tick| tick.closed_fund.clone());
    let body_attribution = crate::organizer_runtime::opening_body_attribution(&foundation);
    let mut session = foundation.into_session()?;
    if captured.continued {
        session.continue_past_final_period()?;
    }
    let (tail, lookup_chain) =
        restore_checkpoint(&mut session, stored, initial_lookup_chain, sources)?;
    revalidate_capture(
        &mut client,
        campaign,
        digest,
        fingerprint,
        captured.tick,
        captured.continued,
        captured.marker.as_ref(),
    )?;
    Ok(DurableMaterialRuntime {
        config: bounded,
        campaign,
        session,
        lookup,
        lookup_chain,
        tail,
        tail_envelope_digest,
        last_receipt: None,
        last_choice_receipts: Vec::new(),
        closed_fund,
        body_attribution,
        history,
        decision: None,
    })
}

/// The observer's order history at the restored tail. The tail's authenticated envelope binds
/// the digest of the checkpoint stored with it, so bytes that differ from that digest, or a
/// digest without bytes, are refused. A tail stored without a checkpoint restores none, and the
/// campaign goes on without them.
fn restore_history(
    foundation: &MaterialRuntimeFoundation,
    tick: u64,
    bytes: Option<Vec<u8>>,
    stored: Option<&StoredMaterialTick<'_>>,
) -> Result<Option<OrderHistory>, MaterialRuntimeError> {
    let Some(stored) = stored else {
        return Ok(OrderHistory::from_opening(
            foundation.material_catalog(),
            foundation.register.state(),
        )
        .ok());
    };
    match (stored.history_checkpoint, bytes) {
        (None, None) => Ok(None),
        (Some(digest), Some(bytes)) if history_checkpoint::digest(&bytes) == digest => {
            let checkpoint = HistoryCheckpoint::decode(&bytes, tick, foundation.digest())
                .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?;
            if checkpoint.lookup_chain != stored.lookup_chain {
                return Err(MaterialRuntimeError::InvalidCheckpoint);
            }
            Ok(Some(checkpoint.orders))
        }
        _ => Err(MaterialRuntimeError::InvalidCheckpoint),
    }
}

fn reconstruct_sources(
    client: &mut Client,
    campaign: CampaignId,
    tick: u64,
    foundation: &MaterialRuntimeFoundation,
    lookup: &OpeningRegister,
    stored: &StoredMaterialTick<'_>,
) -> Result<Vec<AdmittedPublicVenueSource>, MaterialRuntimeError> {
    let scope = foundation.graph.stable_resolver().scenario_scope();
    let components = MaterialComponentIdentity::from_foundation(&foundation.graph_foundation);
    let authority = MaterialReadAuthority::cold(
        scope,
        foundation.digest(),
        &components,
        lookup,
        foundation.material_catalog(),
        foundation.graph.stable_resolver(),
    );
    let mut transaction = client
        .build_transaction()
        .isolation_level(IsolationLevel::RepeatableRead)
        .read_only(true)
        .start()?;
    if super::read_tail_tick(&mut transaction, campaign)? != tick {
        return Err(MaterialRuntimeError::TailConflict);
    }
    let sources = super::venue_restore::reconstruct_sources(
        &mut transaction,
        campaign,
        &foundation.register,
        &stored.register,
        &stored.identity,
        authority,
        stored.lookup_chain,
    )?;
    transaction.commit()?;
    Ok(sources)
}

fn restore_checkpoint(
    session: &mut MaterialReplaySession<HypergraphStore>,
    stored: Option<StoredMaterialTick<'static>>,
    initial_lookup_chain: [u8; 32],
    sources: Option<Vec<AdmittedPublicVenueSource>>,
) -> Result<(Option<IdentifiedMaterialTick>, [u8; 32]), MaterialRuntimeError> {
    let Some(stored) = stored else {
        return Ok((None, initial_lookup_chain));
    };
    // The tail continues from its whole register: a register with the class layer's ledger is rebuilt from
    // the tail's ledger keyframe, and one read without it cannot be followed (PER-412).
    if !stored.register.class_hours_kept() {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    session.restore_full_checkpoint_with_sources(
        stored
            .graph
            .whole()
            .ok_or(MaterialRuntimeError::InvalidCheckpoint)?,
        &stored.material,
        &stored.sections.world_register,
        stored.register.into_owned(),
        sources.ok_or(MaterialRuntimeError::InvalidCheckpoint)?,
    )?;
    if session.current_world_hash()? != stored.identity.result_world_hash() {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    Ok((Some(stored.identity), stored.lookup_chain))
}

fn revalidate_capture(
    client: &mut Client,
    campaign: CampaignId,
    digest: [u8; 32],
    fingerprint: [u8; 32],
    tick: u64,
    continued: bool,
    original_marker: Option<&Row>,
) -> Result<(), MaterialRuntimeError> {
    let mut transaction = client
        .build_transaction()
        .isolation_level(IsolationLevel::RepeatableRead)
        .read_only(true)
        .start()?;
    if super::read_tail_tick(&mut transaction, campaign)? != tick
        || super::runtime::read_continued(&mut transaction, campaign)? != continued
    {
        return Err(MaterialRuntimeError::TailConflict);
    }
    let foundation = super::capture_material_foundation_components(
        &mut transaction,
        campaign,
        digest,
        FoundationReadSource::Runtime,
    )?;
    let marker = if tick == 0 {
        None
    } else {
        super::capture_marker(
            &mut transaction,
            StoredTickReadSource::Runtime,
            campaign,
            i64::try_from(tick).map_err(|_| MaterialRuntimeError::Bounds)?,
        )?
    };
    transaction.commit()?;
    if foundation.capture_fingerprint()? != fingerprint {
        return Err(MaterialRuntimeError::FoundationMismatch);
    }
    if capture_identity::rows_digest(marker.iter())?
        != capture_identity::rows_digest(original_marker)?
    {
        return Err(MaterialRuntimeError::TailConflict);
    }
    // A subsequent concurrent advance remains possible. Admission reserves no
    // campaign; the backend and the writer retain their expected-tail checks.
    Ok(())
}
