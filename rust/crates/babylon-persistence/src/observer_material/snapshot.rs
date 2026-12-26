//! Leaf implementation for the parent module; public paths stay on the parent.

use super::storage_witness;
use super::storage_witness::WitnessStart;
use crate::history_checkpoint;
use crate::history_checkpoint::HistoryCheckpoint;
use crate::material_storage::MaterialProvenance;
use crate::material_storage::PeriodPackages;

use crate::production_projection::diagnostics::{self, Stage};

use babylon_tick::material_replay::IdentifiedMaterialTick;
use babylon_tick::material_world::{
    MaterialReceiptHandle, MaterialTickReceipts, MaterialWorldRegister,
};

use postgres::{Config, GenericClient};

use std::ops::Deref;
use std::sync::Arc;

use crate::economic_catalog::EconomicProjectionView;
use crate::economic_content;
use crate::economic_content::{
    EconomicContentAdmission, EconomicContentHandle, EconomicContentRef,
};
use crate::economic_flows::{self, EconomicPaymentPeriod};
use crate::identity::CampaignId;
use crate::material_runtime;
use crate::material_runtime::StoredMaterialTick;
use crate::material_runtime::{FoundationReadSource, ObserverEndpointLookup};
use crate::material_storage::AdmittedReceiptWitness;
use crate::material_storage::LookupAnchor;
use crate::material_storage::OpeningRegister;
use crate::michigan_economy;
use crate::observer_reader::{CommittedMaterialReceipts, CompanyOrders};
use crate::observer_reader::{
    ObserverEconomyError, ObserverVisibility, ProductionHistoryTarget, ProductionOutputPoint,
};
use crate::production_observation::ProductionSnapshot;
use crate::production_observation::ProductionStaffingAccount;
use crate::production_projection;
use crate::production_projection::history::OrderHistory;
use crate::production_projection::metadata::Metadata;
use crate::production_projection::sites;
use crate::production_projection::sites::Quantities;
use crate::production_projection::staffing;
use crate::recorded_labor::{RecordedLaborLedger, RecordedLaborPeriod};
use crate::site_financial_statements::{self, SiteFinancialStatements, SiteStatementsError};
use babylon_kernel::content_digest;
use babylon_material_circuit::CircuitAccounting;
use babylon_material_circuit::SiteId;
use babylon_material_circuit::{HouseholdContributionReceipt, HouseholdTimeAccounting};
use babylon_tick::material_world;
use diagnostics::Timing;
use postgres::Error;
use postgres::Row;
use uuid::Uuid;

pub(crate) struct MaterialObservation {
    pub(crate) foundation_digest: String,
    pub(crate) production: Option<ProductionSnapshot>,
    pub(crate) nominal_world_hash: Option<String>,
}

#[derive(Clone)]
pub(crate) struct MaterialObservationRow {
    pub(crate) row_campaign: Uuid,
    pub(crate) row_tick: i64,
    pub(crate) register_storage_bytes: Vec<u8>,
    pub(crate) lookup_delta: Option<Vec<u8>>,
    pub(crate) receipts: Option<Vec<u8>>,
    pub(crate) identity: Option<Vec<u8>>,
    pub(crate) content_hash: Option<Vec<u8>>,
}

pub(crate) fn decode_material_row(row: &Row) -> Result<MaterialObservationRow, Error> {
    Ok(MaterialObservationRow {
        row_campaign: row.try_get(0)?,
        row_tick: row.try_get(1)?,
        register_storage_bytes: row.try_get(2)?,
        lookup_delta: row.try_get(6)?,
        receipts: row.try_get(3)?,
        identity: row.try_get(4)?,
        content_hash: row.try_get(5)?,
    })
}

pub(crate) struct MaterialHeader {
    pub(crate) foundation_digest: Vec<u8>,
    pub(crate) admission: Option<EconomicContentHandle>,
}

/// Whether the player chose to keep playing past the campaign's final period (ADR370).
fn header_continued(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
) -> Result<bool, ObserverEconomyError> {
    transaction
        .query_opt(
            "SELECT continued FROM public.v_material_campaign_identity_v2 WHERE campaign_id=$1",
            &[campaign.as_uuid()],
        )
        .map_err(|_| ObserverEconomyError::Database)?
        .ok_or(ObserverEconomyError::CampaignAbsent)?
        .try_get(0)
        .map_err(|_| ObserverEconomyError::InvalidProjection)
}

pub(crate) fn read_material_header(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    tick: u64,
    visibility: ObserverVisibility,
    cached: Option<&EconomicContentHandle>,
) -> Result<Option<MaterialHeader>, ObserverEconomyError> {
    let header = transaction.query_opt("SELECT campaign_id, preset_id, duration_kind, final_period, content_sha256, foundation_sha256, continued FROM public.v_material_campaign_identity_v2 WHERE campaign_id=$1", &[campaign.as_uuid()]).map_err(|_| ObserverEconomyError::Database)?;
    let Some(header) = header else {
        return Ok(None);
    };
    let row_campaign: Uuid = header
        .try_get(0)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let preset_id: String = header
        .try_get(1)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let duration = crate::material_runtime::read_duration(&header)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let content: Vec<u8> = header
        .try_get("content_sha256")
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let foundation_digest: Vec<u8> = header
        .try_get("foundation_sha256")
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let continued: bool = header
        .try_get("continued")
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    economic_content::validate_economic_header(
        &preset_id,
        duration,
        continued,
        &content,
        &foundation_digest,
        tick,
    )
    .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
    if &row_campaign != campaign.as_uuid() {
        return Err(ObserverEconomyError::ScenarioMismatch);
    }
    let admission = if visibility == ObserverVisibility::FullObserver {
        let _foundation_timing = Timing::start(Stage::FoundationLoad, 0);
        let expected = foundation_digest
            .as_slice()
            .try_into()
            .map_err(|_| ObserverEconomyError::InvalidProjection)?;
        let captured = material_runtime::capture_material_foundation_components(
            transaction,
            campaign,
            expected,
            FoundationReadSource::FullObserver,
        )
        .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
        if let Some(cached) = cached {
            cached
                .validate_header(duration, continued, &content, &foundation_digest, tick)
                .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
            if cached.preset_id() != preset_id {
                return Err(ObserverEconomyError::ScenarioMismatch);
            }
            captured
                .validate_against(cached)
                .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
            Some(cached.clone())
        } else {
            let rebuilt = captured
                .admit()
                .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
            let economic_timing = Timing::start(Stage::FoundationEconomicAdmission, 0);
            let admitted = EconomicContentAdmission::from_foundation(rebuilt)
                .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
            drop(economic_timing);
            if admitted.preset_id() != preset_id {
                return Err(ObserverEconomyError::ScenarioMismatch);
            }
            admitted
                .validate_header(duration, continued, &content, &foundation_digest, tick)
                .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
            Some(EconomicContentHandle::new(admitted))
        }
    } else {
        // Public header shape is valid. Config, seed quantities and material
        // identities remain opaque to this capability; no independent admission
        // of those hidden values is claimed.
        None
    };
    Ok(Some(MaterialHeader {
        foundation_digest,
        admission,
    }))
}

/// Authenticated, bounded read cache. It cannot supply simulation inputs.
#[derive(Clone)]
pub struct ObserverMaterialCursor {
    campaign: CampaignId,
    admission: EconomicContentRef,
    admission_digest: [u8; 32],
    displayed_close: Option<ObserverFrameClose>,
    history: MaterialHistory,
}

/// Shared evidence for the period on screen, even when reusable history is further ahead.
#[derive(Clone)]
pub(crate) struct ObserverFrameClose {
    pub(crate) register: PeriodRegister,
    pub(crate) identity: IdentifiedMaterialTick,
    pub(crate) orders: CompanyOrders,
    pub(crate) receipts: MaterialReceiptHandle,
    opening: MaterialRegisterBoundary,
}

/// One closed period as the pages of the full view read it, whoever holds it: a reader that authenticated it from
/// the save, or the game that is closing it.
#[derive(Clone, Copy)]
pub(crate) struct ClosedFrame<'a> {
    pub(crate) identity: &'a IdentifiedMaterialTick,
    pub(crate) opening: &'a MaterialWorldRegister,
    pub(crate) register: &'a MaterialWorldRegister,
    pub(crate) receipts: &'a MaterialTickReceipts,
    pub(crate) orders: &'a CompanyOrders,
}

impl ObserverFrameClose {
    pub(crate) fn frame<'a>(&'a self, admission: &'a EconomicContentAdmission) -> ClosedFrame<'a> {
        ClosedFrame {
            identity: &self.identity,
            opening: self.opening.resolve(admission),
            register: &self.register,
            receipts: &self.receipts,
            orders: &self.orders,
        }
    }
}

/// Separate identities copied from the successfully authenticated opening.
/// The composite material foundation includes the graph foundation; its digest
/// is not the digest of that graph component or its projected graph state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObserverOpeningFoundations {
    pub material_foundation_sha256: [u8; 32],
    pub graph_foundation_sha256: [u8; 32],
}

impl ObserverMaterialCursor {
    pub(crate) fn labor_opening<'a>(
        &'a self,
        foundation: &'a EconomicContentAdmission,
    ) -> Result<&'a MaterialWorldRegister, ObserverEconomyError> {
        self.history
            .opening(foundation)
            .ok_or(ObserverEconomyError::InvalidProjection)
    }

    pub(crate) fn advance_recorded_labor(
        &self,
        foundation: &EconomicContentAdmission,
        source: &CommittedMaterialReceipts,
        ledger: &mut RecordedLaborLedger,
    ) -> Result<RecordedLaborPeriod, ObserverEconomyError> {
        let opening = self
            .history
            .opening(foundation)
            .ok_or(ObserverEconomyError::InvalidProjection)?;
        ledger
            .advance(
                foundation.material_catalog(),
                opening,
                self.history.register(foundation),
                &source.receipts,
            )
            .map_err(ObserverEconomyError::RecordedLabor)
    }

    pub(crate) fn economic_payments(
        &self,
        foundation: &EconomicContentAdmission,
        source: CommittedMaterialReceipts,
    ) -> Result<EconomicPaymentPeriod, ObserverEconomyError> {
        let previous = self
            .history
            .opening(foundation)
            .ok_or(ObserverEconomyError::InvalidProjection)?;
        economic_flows::project(
            source,
            foundation,
            previous,
            self.history.register(foundation),
        )
        .map_err(ObserverEconomyError::EconomicFlow)
    }

    /// The campaign admission this cursor's evidence belongs to, when still alive.
    #[must_use]
    pub fn admission_handle(&self) -> Option<EconomicContentHandle> {
        self.admission.upgrade()
    }
    pub(crate) fn displayed_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        foundation: [u8; 32],
        hash: [u8; 32],
    ) -> Result<(EconomicContentHandle, &ObserverFrameClose), ObserverEconomyError> {
        let admission = self
            .admission(campaign)
            .ok_or(ObserverEconomyError::SourceChanged)?;
        let close = self
            .displayed_close
            .as_ref()
            .ok_or(ObserverEconomyError::SourceChanged)?;
        if admission.digest() != foundation
            || close.identity.resolve_tick() != tick
            || close.identity.tick_content_hash().as_bytes() != &hash
        {
            return Err(ObserverEconomyError::SourceChanged);
        }
        Ok((admission, close))
    }
    pub(crate) fn admission(&self, campaign: CampaignId) -> Option<EconomicContentHandle> {
        (self.campaign == campaign)
            .then(|| self.admission.upgrade())
            .flatten()
    }
    /// The receipts of the period this cursor was read from, with the founding they belong to. `None` for another
    /// period or campaign, and where the reader that owns the founding has let it go.
    pub(crate) fn receipts_as_read(
        &self,
        campaign: CampaignId,
        tick: u64,
    ) -> Option<Result<(EconomicContentHandle, CommittedMaterialReceipts), ObserverEconomyError>>
    {
        let close = self
            .displayed_close
            .as_ref()
            .filter(|close| close.identity.resolve_tick() == tick)?;
        if self.completed_tick() != tick {
            return None;
        }
        let admission = self.admission(campaign)?;
        let receipts =
            read_committed_receipts(campaign, tick, &admission, &self.history, &close.identity);
        Some(receipts.map(|receipts| (admission, receipts)))
    }
    #[must_use]
    pub fn completed_tick(&self) -> u64 {
        self.history.register.completed_tick()
    }

    /// Borrow the immutable register from the last successful complete observation.
    /// This is retained historical evidence; a later read still authenticates the
    /// database prefix before reuse. No state or canonical bytes are copied.
    #[must_use]
    pub fn current_register(&self) -> Option<&MaterialWorldRegister> {
        match &self.history.register {
            MaterialRegisterBoundary::Foundation => None,
            MaterialRegisterBoundary::Period(register) => Some(register),
        }
    }

    /// Borrow the exact authenticated opening while its admitted reader owner is
    /// alive. The callback cannot retain a register reference; neither the typed
    /// state nor canonical bytes are copied or added to the cursor's ownership.
    /// # Errors
    /// Refuses another campaign, a positive period, changed admission or an owner
    /// already released. A cursor is evidence of its successful read, not a fresh
    /// database authentication for later inputs.
    pub fn with_opening_register<T>(
        &self,
        campaign: CampaignId,
        observe: impl FnOnce(&MaterialWorldRegister) -> T,
    ) -> Result<T, ObserverEconomyError> {
        let owner = self.opening_admission(campaign)?;
        Ok(observe(owner.initial_register()))
    }

    /// Copy the distinct foundation digests from the original admitted read.
    /// No register, canonical export, or admission owner is retained or copied.
    /// This is evidence of that opening read, not a new database authentication.
    /// # Errors
    /// Refuses another campaign, a period cursor, changed admission, or an owner
    /// already released. Call before dropping the reader that owns admission.
    pub fn opening_foundations(
        &self,
        campaign: CampaignId,
    ) -> Result<ObserverOpeningFoundations, ObserverEconomyError> {
        let owner = self.opening_admission(campaign)?;
        Ok(ObserverOpeningFoundations {
            material_foundation_sha256: owner.digest(),
            graph_foundation_sha256: owner.graph_digest,
        })
    }

    fn opening_admission(
        &self,
        campaign: CampaignId,
    ) -> Result<EconomicContentHandle, ObserverEconomyError> {
        if self.history.register != MaterialRegisterBoundary::Foundation {
            return Err(ObserverEconomyError::TickAbsent);
        }
        let owner = self
            .admission(campaign)
            .ok_or(ObserverEconomyError::InvalidProjection)?;
        if owner.digest() != self.admission_digest {
            return Err(ObserverEconomyError::ScenarioMismatch);
        }
        Ok(owner)
    }
}

#[derive(Clone)]
pub(crate) struct MaterialHistory {
    pub(super) lookup: OpeningRegister,
    pub(super) lookup_chain: [u8; 32],
    pub(super) previous_lookup_chain: Option<[u8; 32]>,
    pub(super) register: MaterialRegisterBoundary,
    pub(super) opening: Option<MaterialRegisterBoundary>,
    pub(super) receipt: Option<(MaterialReceiptHandle, [u8; 32])>,
    receipt_witness: Option<AdmittedReceiptWitness>,
    pub(super) orders: OrderHistory,
    pub(super) prior_world: Option<[u8; 32]>,
    storage_start: WitnessStart,
    storage_prefix: [u8; 32],
    /// The stored checkpoint this history resumed from, when it did not fold from the founding.
    pub(super) anchor: Option<HistoryAnchor>,
}

/// The stored history checkpoint a history resumed from: its period and the SHA-256 of its
/// bytes. The period's authenticated envelope binds that digest (family 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HistoryAnchor {
    pub(super) tick: u64,
    pub(super) digest: [u8; 32],
}

/// A stored period's identity bytes, the digest of its canonical receipt bytes and its stored
/// content hash: what binds its receipts to the period.
#[derive(Clone, Copy)]
struct PeriodEvidence<'a> {
    identity: &'a [u8],
    receipt_digest: [u8; 32],
    content_hash: Option<&'a [u8]>,
}

/// How one appended period reaches the order history after it.
pub(super) enum PeriodFold {
    /// Validate the period's lifecycle and record its orders, as a replay from the founding does.
    Replay,
    /// Adopt the order history of the checkpoint stored with the period.
    Checkpoint(OrderHistory),
}

/// One completed period register shared by every clone of an observation history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PeriodRegister(
    // STYLE-EXCEPTION(EXC-04): history clones share the immutable completed register.
    Arc<MaterialWorldRegister>,
);
impl PeriodRegister {
    fn new(register: MaterialWorldRegister) -> Self {
        // STYLE-EXCEPTION(EXC-04): first shared owner of the completed register.
        Self(Arc::new(register))
    }
}
impl Deref for PeriodRegister {
    type Target = MaterialWorldRegister;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Foundation state belongs to the immutable admission. A history owns only
/// committed period registers, including the previous period needed by proofs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MaterialRegisterBoundary {
    Foundation,
    Period(PeriodRegister),
}

impl MaterialRegisterBoundary {
    fn resolve<'a>(&'a self, expected: &'a EconomicContentAdmission) -> &'a MaterialWorldRegister {
        match self {
            Self::Foundation => expected.initial_register(),
            Self::Period(register) => register,
        }
    }

    pub(super) fn completed_tick(&self) -> u64 {
        match self {
            Self::Foundation => 0,
            Self::Period(register) => register.completed_tick(),
        }
    }
}

impl MaterialHistory {
    pub(super) fn receipt(&self) -> Option<(&MaterialTickReceipts, [u8; 32])> {
        self.receipt
            .as_ref()
            .map(|(rows, digest)| (&**rows, *digest))
    }

    pub(super) fn register<'a>(
        &'a self,
        expected: &'a EconomicContentAdmission,
    ) -> &'a MaterialWorldRegister {
        self.register.resolve(expected)
    }

    pub(super) fn opening<'a>(
        &'a self,
        expected: &'a EconomicContentAdmission,
    ) -> Option<&'a MaterialWorldRegister> {
        self.opening
            .as_ref()
            .map(|register| register.resolve(expected))
    }

    pub(super) fn new(expected: &EconomicContentAdmission) -> Result<Self, ObserverEconomyError> {
        let lookup = expected
            .opening()
            .map_err(|_| ObserverEconomyError::InvalidProjection)?
            .clone();
        let lookup_chain = crate::material_storage::initial_lookup_chain(&lookup)
            .map_err(|_| ObserverEconomyError::InvalidProjection)?;
        Ok(Self {
            lookup,
            lookup_chain,
            previous_lookup_chain: None,
            register: MaterialRegisterBoundary::Foundation,
            opening: None,
            receipt: None,
            receipt_witness: None,
            orders: OrderHistory::from_opening(
                expected.material_catalog(),
                expected.initial_register().state(),
            )
            .map_err(|error| {
                let _ = diagnostics::projection::<()>(Stage::InitialHistory, 0, Err(error));
                ObserverEconomyError::InvalidProjection
            })?,
            prior_world: None,
            storage_start: WitnessStart::Founding,
            storage_prefix: storage_witness::seed(),
            anchor: None,
        })
    }

    /// A history that resumes from the checkpoint stored with period `tick`, whose bytes hash to
    /// `digest`. Rows `tick - 1` and `tick` must be appended next, through
    /// [`Self::admit_opening_period`] and then [`Self::append_decoded`] with that checkpoint's
    /// orders, before any later period.
    fn resuming(
        expected: &EconomicContentAdmission,
        checkpoint: &HistoryCheckpoint,
        digest: [u8; 32],
    ) -> Result<Self, ObserverEconomyError> {
        let lookup = expected
            .opening()
            .map_err(|_| ObserverEconomyError::InvalidProjection)?
            .clone();
        let tick = checkpoint.resolve_tick;
        Ok(Self {
            lookup,
            lookup_chain: checkpoint.previous_lookup_chain,
            previous_lookup_chain: None,
            register: MaterialRegisterBoundary::Foundation,
            opening: None,
            receipt: None,
            receipt_witness: None,
            orders: OrderHistory::default(),
            prior_world: None,
            storage_start: WitnessStart::Checkpoint { tick },
            storage_prefix: storage_witness::anchored_seed(tick, digest),
            anchor: Some(HistoryAnchor { tick, digest }),
        })
    }

    /// Admit the period before a resumed checkpoint as this history's register. Its lookup chain
    /// comes from the checkpoint, and its identity must bind its register and receipts. Its own
    /// lifecycle is not validated: the checkpoint carries the order history its fold produced, and
    /// the next period's identity binds this register as its prior world.
    fn admit_opening_period(
        &mut self,
        campaign: CampaignId,
        expected: &EconomicContentAdmission,
        index: u64,
        row: MaterialObservationRow,
    ) -> Result<(), ObserverEconomyError> {
        if index == 0
            || self.register != MaterialRegisterBoundary::Foundation
            || self.anchor.map(|anchor| anchor.tick) != index.checked_add(1)
        {
            return Err(diagnostics::invalid(Stage::MaterialRow, index));
        }
        let fingerprint = storage_witness::fingerprint(&row)?;
        let MaterialObservationRow {
            row_campaign,
            row_tick,
            register_storage_bytes,
            lookup_delta,
            receipts,
            identity,
            content_hash,
        } = row;
        if &row_campaign != campaign.as_uuid() || u64::try_from(row_tick).ok() != Some(index) {
            return Err(diagnostics::invalid(Stage::MaterialRow, index));
        }
        let lookup = crate::material_storage::read_period_lookup(
            &self.lookup,
            index,
            lookup_delta
                .as_deref()
                .ok_or(ObserverEconomyError::InvalidProjection)?,
            LookupAnchor::Current(self.lookup_chain),
        )
        .map_err(|_| diagnostics::invalid(Stage::LookupDecode, index))?;
        let admitted = crate::material_storage::decode_typed(
            MaterialProvenance {
                catalog: expected.material_catalog(),
                opening: &self.lookup,
                resolver: Some(expected.stable_resolver()),
            },
            index,
            PeriodPackages::stored_form(
                &register_storage_bytes,
                receipts
                    .as_deref()
                    .ok_or(ObserverEconomyError::InvalidProjection)?,
            ),
            &lookup.lookup,
            lookup.chain,
        )
        .map_err(|_| diagnostics::invalid(Stage::StorageDecode, index))?;
        let register = admitted.register;
        let receipt_digest = content_digest::sha256_of(&admitted.receipt_bytes);
        drop(admitted.receipt_bytes);
        drop(admitted.receipts);
        drop(admitted.receipt_witness);
        drop(register_storage_bytes);
        let identity = IdentifiedMaterialTick::decode(
            identity
                .as_deref()
                .ok_or(ObserverEconomyError::InvalidProjection)?,
        )
        .map_err(|_| diagnostics::invalid(Stage::ReceiptIdentity, index))?;
        if register.completed_tick() != index
            || identity.resolve_tick() != index
            || identity.foundation_digest() != expected.digest()
            || content_hash.as_deref() != Some(identity.tick_content_hash().as_bytes().as_slice())
            || receipt_digest != identity.receipt_digest()
            || material_world::nominal_material_world_hash(identity.graph_world_after(), &register)
                != identity.result_world_hash()
        {
            return diagnostics::observer(
                Stage::ReceiptBinding,
                index,
                Err(ObserverEconomyError::InvalidProjection),
            );
        }
        self.register = MaterialRegisterBoundary::Period(PeriodRegister::new(register));
        self.previous_lookup_chain = Some(lookup.previous_chain);
        self.prior_world = Some(identity.result_world_hash());
        self.storage_prefix = storage_witness::append(self.storage_prefix, fingerprint);
        Ok(())
    }

    fn append(
        &mut self,
        campaign: CampaignId,
        expected: &EconomicContentAdmission,
        index: u64,
        row: Row,
    ) -> Result<(), ObserverEconomyError> {
        let decoded = diagnostics::observer(
            Stage::MaterialRow,
            index,
            decode_material_row(&row).map_err(|_| ObserverEconomyError::InvalidProjection),
        )?;
        // Release the driver's backing buffers before canonical admission starts.
        drop(row);
        self.append_decoded(campaign, expected, index, decoded, PeriodFold::Replay)
    }

    pub(super) fn append_decoded(
        &mut self,
        campaign: CampaignId,
        expected: &EconomicContentAdmission,
        index: u64,
        row: MaterialObservationRow,
        fold: PeriodFold,
    ) -> Result<(), ObserverEconomyError> {
        if !self.folds_next(index, &fold) {
            return Err(diagnostics::invalid(Stage::MaterialRow, index));
        }
        let fingerprint = storage_witness::fingerprint(&row)?;
        let MaterialObservationRow {
            row_campaign,
            row_tick,
            register_storage_bytes,
            lookup_delta,
            receipts,
            identity,
            content_hash,
        } = row;
        if &row_campaign != campaign.as_uuid() || u64::try_from(row_tick).ok() != Some(index) {
            return Err(diagnostics::invalid(Stage::MaterialRow, index));
        }
        if index == 0 {
            if self.anchor.is_some()
                || lookup_delta.is_some()
                || receipts.is_some()
                || identity.is_some()
                || content_hash.is_some()
            {
                return Err(ObserverEconomyError::ScenarioMismatch);
            }
            self.admit_opening(expected, register_storage_bytes)?;
            self.storage_prefix = storage_witness::append(self.storage_prefix, fingerprint);
            return Ok(());
        }
        // This history is a detached read candidate, never a published cursor.
        // The next append needs only the current register, order index and hashes;
        // obsolete prior state/receipts must not overlap the next full admission.
        self.opening = None;
        self.receipt = None;
        self.receipt_witness = None;
        let delta = lookup_delta
            .as_deref()
            .ok_or(ObserverEconomyError::InvalidProjection)?;
        let lookup = crate::material_storage::read_period_lookup(
            &self.lookup,
            index,
            delta,
            LookupAnchor::Previous(self.lookup_chain),
        )
        .map_err(|_| diagnostics::invalid(Stage::LookupDecode, index))?;
        let admitted = crate::material_storage::decode_typed(
            MaterialProvenance {
                catalog: expected.material_catalog(),
                opening: &self.lookup,
                resolver: Some(expected.stable_resolver()),
            },
            index,
            PeriodPackages::stored_form(
                &register_storage_bytes,
                receipts
                    .as_deref()
                    .ok_or(ObserverEconomyError::InvalidProjection)?,
            ),
            &lookup.lookup,
            lookup.chain,
        )
        .map_err(|_| diagnostics::invalid(Stage::StorageDecode, index))?;
        let next = admitted.register;
        if next.completed_tick() != index {
            return Err(diagnostics::invalid(Stage::RegisterDecode, index));
        }
        // Complete codec admission already owns the typed register and receipts.
        // Bind the original canonical receipt bytes, then release serialization
        // and SQL package buffers before lifecycle/order validation allocates.
        let receipt_digest = content_digest::sha256_of(&admitted.receipt_bytes);
        drop(admitted.receipt_bytes);
        drop(register_storage_bytes);
        drop(lookup_delta);
        drop(receipts);
        self.append_receipt(
            expected,
            &next,
            PeriodEvidence {
                identity: identity
                    .as_deref()
                    .ok_or(ObserverEconomyError::InvalidProjection)?,
                receipt_digest,
                content_hash: content_hash.as_deref(),
            },
            admitted.receipts,
            fold,
        )?;
        self.receipt_witness = Some(admitted.receipt_witness);
        let previous = std::mem::replace(
            &mut self.register,
            MaterialRegisterBoundary::Period(PeriodRegister::new(next)),
        );
        self.previous_lookup_chain = Some(self.lookup_chain);
        self.lookup_chain = lookup.chain;
        self.opening = Some(previous);
        self.storage_prefix = storage_witness::append(self.storage_prefix, fingerprint);
        Ok(())
    }

    /// Whether `index` is the next period this history folds, and `fold` the fold it takes: a
    /// checkpoint's orders only for the period the history resumed from.
    fn folds_next(&self, index: u64, fold: &PeriodFold) -> bool {
        let next = if index == 0 {
            self.register.completed_tick() == 0
        } else {
            self.register.completed_tick().checked_add(1) == Some(index)
        };
        next && matches!(fold, PeriodFold::Checkpoint(_))
            == self.anchor.is_some_and(|anchor| anchor.tick == index)
    }

    /// Admit the founding row: exactly the opening bytes the foundation reader already admitted.
    fn admit_opening(
        &self,
        expected: &EconomicContentAdmission,
        register_storage_bytes: Vec<u8>,
    ) -> Result<(), ObserverEconomyError> {
        if self.register(expected) != expected.initial_register() {
            return Err(ObserverEconomyError::ScenarioMismatch);
        }
        // The foundation reader already admitted these exact canonical bytes.
        // The view aliases the same opening column. Keep the admitted owner
        // rather than allocating and decoding a second full national register.
        if register_storage_bytes != expected.initial_register().canonical_bytes() {
            // Preserve malformed-register diagnostics on the refusal path.
            drop(
                MaterialWorldRegister::decode_external_with_resolver(
                    expected.material_catalog(),
                    register_storage_bytes,
                    expected.stable_resolver(),
                )
                .map_err(|_| diagnostics::invalid(Stage::RegisterDecode, 0))?,
            );
            return Err(ObserverEconomyError::ScenarioMismatch);
        }
        Ok(())
    }

    fn append_receipt(
        &mut self,
        expected: &EconomicContentAdmission,
        next: &MaterialWorldRegister,
        evidence: PeriodEvidence<'_>,
        receipt: MaterialReceiptHandle,
        fold: PeriodFold,
    ) -> Result<(), ObserverEconomyError> {
        let PeriodEvidence {
            identity,
            receipt_digest,
            content_hash,
        } = evidence;
        let index = next.completed_tick();
        let prior_register = self.register.resolve(expected);
        let identity = IdentifiedMaterialTick::decode(identity)
            .map_err(|_| diagnostics::invalid(Stage::ReceiptIdentity, index))?;
        if identity.resolve_tick() != index
            || identity.foundation_digest() != expected.digest()
            || content_hash != Some(identity.tick_content_hash().as_bytes().as_slice())
            || receipt_digest != identity.receipt_digest()
            || material_world::nominal_material_world_hash(identity.graph_world_after(), next)
                != identity.result_world_hash()
            || material_world::nominal_material_world_hash(
                identity.graph_world_before(),
                prior_register,
            ) != identity.prior_world_hash()
            || self
                .prior_world
                .is_some_and(|prior| prior != identity.prior_world_hash())
        {
            return diagnostics::observer(
                Stage::ReceiptBinding,
                index,
                Err(ObserverEconomyError::InvalidProjection),
            );
        }
        if receipt.resolve_tick != identity.resolve_tick() {
            return diagnostics::observer(
                Stage::ReceiptTick,
                index,
                Err(ObserverEconomyError::InvalidProjection),
            );
        }
        match fold {
            PeriodFold::Replay => {
                let period_orders = crate::production_projection::lifecycle::validate_period(
                    expected.material_catalog(),
                    prior_register.state(),
                    next.state(),
                    &receipt,
                )
                .map_err(|error| {
                    let _ =
                        diagnostics::projection::<()>(Stage::PeriodLifecycle, index, Err(error));
                    ObserverEconomyError::InvalidProjection
                })?;
                // This history belongs to the detached read candidate. The outer
                // reader publishes it only after every admission and commit succeeds.
                // A refusal discards the candidate, so a second index copy is redundant.
                let order_timing = Timing::start(Stage::OrderHistory, index);
                self.orders
                    .record(
                        expected.material_catalog(),
                        prior_register.state(),
                        &period_orders,
                    )
                    .map_err(|error| {
                        let _ =
                            diagnostics::projection::<()>(Stage::OrderHistory, index, Err(error));
                        ObserverEconomyError::InvalidProjection
                    })?;
                drop(order_timing);
            }
            // The period's envelope binds the checkpoint's digest; the endpoint reader
            // authenticates that binding before any projection of this history is returned.
            PeriodFold::Checkpoint(orders) => self.orders = orders,
        }
        self.receipt = Some((receipt, identity.receipt_digest()));
        self.prior_world = Some(identity.result_world_hash());
        Ok(())
    }
}

const MATERIAL_PAGE_ROWS: u64 = 4;

pub(crate) fn material_rows(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    start: u64,
    through: u64,
) -> Result<Vec<Row>, ObserverEconomyError> {
    let start_sql = i64::try_from(start).map_err(|_| ObserverEconomyError::TickAbsent)?;
    let through_sql = i64::try_from(through).map_err(|_| ObserverEconomyError::TickAbsent)?;
    let rows = transaction.query("SELECT campaign_id, resolve_tick, register_storage_bytes, receipt_storage_bytes, identity_bytes, tick_content_hash, lookup_delta_bytes FROM public.v_observer_material_state_v1 WHERE campaign_id=$1 AND resolve_tick >= $2 AND resolve_tick <= $3 ORDER BY resolve_tick LIMIT 4", &[campaign.as_uuid(), &start_sql, &through_sql]).map_err(|_| ObserverEconomyError::Database)?;
    let expected = through
        .checked_sub(start)
        .and_then(|n| n.checked_add(1))
        .ok_or(ObserverEconomyError::TickAbsent)?
        .min(MATERIAL_PAGE_ROWS);
    if u64::try_from(rows.len()).ok() != Some(expected) {
        return Err(ObserverEconomyError::TickAbsent);
    }
    Ok(rows)
}

pub(crate) fn extend_history(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    expected: &EconomicContentAdmission,
    history: &mut MaterialHistory,
    mut start: u64,
    through: u64,
) -> Result<(), ObserverEconomyError> {
    while start <= through {
        for row in material_rows(transaction, campaign, start, through)? {
            history.append(campaign, expected, start, row)?;
            start = start
                .checked_add(1)
                .ok_or(ObserverEconomyError::TickAbsent)?;
        }
    }
    Ok(())
}

/// The latest stored history checkpoint for a read of `tick`: that period's own, else the
/// previous period's. Either period is an endpoint whose envelope the read authenticates. A
/// checkpoint is never taken from period 1, whose fold from the founding is one period.
fn latest_checkpoint(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    tick: u64,
) -> Result<Option<(u64, Vec<u8>)>, ObserverEconomyError> {
    checkpoint_between(transaction, campaign, tick.saturating_sub(1).max(2), tick)
}

fn checkpoint_between(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    first: u64,
    last: u64,
) -> Result<Option<(u64, Vec<u8>)>, ObserverEconomyError> {
    if first > last {
        return Ok(None);
    }
    let first = i64::try_from(first).map_err(|_| ObserverEconomyError::TickAbsent)?;
    let last = i64::try_from(last).map_err(|_| ObserverEconomyError::TickAbsent)?;
    let Some(row) = transaction
        .query_opt(
            "SELECT resolve_tick, checkpoint_bytes FROM public.v_observer_history_checkpoint_v1 \
             WHERE campaign_id=$1 AND resolve_tick BETWEEN $2 AND $3 \
             ORDER BY resolve_tick DESC LIMIT 1",
            &[campaign.as_uuid(), &first, &last],
        )
        .map_err(|_| ObserverEconomyError::Database)?
    else {
        return Ok(None);
    };
    let tick: i64 = row
        .try_get(0)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let bytes: Vec<u8> = row
        .try_get(1)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    Ok(Some((
        u64::try_from(tick).map_err(|_| ObserverEconomyError::InvalidProjection)?,
        bytes,
    )))
}

/// Resume a history from the checkpoint stored with `tick`: admit the previous period's
/// register, then the checkpoint's own period with the checkpoint's order history. Bytes that do
/// not decode for this campaign and period are refused, never replayed around. The caller must
/// authenticate the anchor against the period's envelope before it returns any projection.
fn resume_history(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    expected: &EconomicContentAdmission,
    tick: u64,
    bytes: &[u8],
) -> Result<MaterialHistory, ObserverEconomyError> {
    let opening = tick
        .checked_sub(1)
        .ok_or(ObserverEconomyError::InvalidProjection)?;
    let mut rows = material_rows(transaction, campaign, opening, tick)?.into_iter();
    let (Some(previous), Some(current), None) = (rows.next(), rows.next(), rows.next()) else {
        return Err(ObserverEconomyError::TickAbsent);
    };
    let previous =
        decode_material_row(&previous).map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let current =
        decode_material_row(&current).map_err(|_| ObserverEconomyError::InvalidProjection)?;
    MaterialHistory::resume(campaign, expected, tick, bytes, previous, current)
}

impl MaterialHistory {
    /// Resume from the checkpoint bytes stored with `tick` and the stored rows of `tick - 1` and
    /// `tick`. See [`resume_history`].
    pub(super) fn resume(
        campaign: CampaignId,
        expected: &EconomicContentAdmission,
        tick: u64,
        bytes: &[u8],
        previous: MaterialObservationRow,
        current: MaterialObservationRow,
    ) -> Result<Self, ObserverEconomyError> {
        let digest = history_checkpoint::digest(bytes);
        let checkpoint = HistoryCheckpoint::decode(bytes, tick, expected.digest())
            .map_err(|_| diagnostics::invalid(Stage::InitialHistory, tick))?;
        let mut history = Self::resuming(expected, &checkpoint, digest)?;
        let chain = checkpoint.lookup_chain;
        let opening = tick
            .checked_sub(1)
            .ok_or(ObserverEconomyError::InvalidProjection)?;
        history.admit_opening_period(campaign, expected, opening, previous)?;
        history.append_decoded(
            campaign,
            expected,
            tick,
            current,
            PeriodFold::Checkpoint(checkpoint.orders),
        )?;
        if history.lookup_chain != chain {
            return Err(diagnostics::invalid(Stage::LookupDecode, tick));
        }
        Ok(history)
    }
}

pub(crate) fn history_for_read(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    tick: u64,
    expected: &EconomicContentAdmission,
    cursor: &mut Option<ObserverMaterialCursor>,
) -> Result<MaterialHistory, ObserverEconomyError> {
    let reuse = cursor.as_ref().is_some_and(|c| {
        c.campaign == campaign
            && c.admission_digest == expected.digest()
            && c.completed_tick() <= tick
    });
    // A reusable cursor at most one period behind folds no more than a checkpoint would decode.
    let near = reuse
        && cursor
            .as_ref()
            .is_some_and(|c| c.completed_tick().saturating_add(1) >= tick);
    if !near {
        if let Some((stored, bytes)) = latest_checkpoint(transaction, campaign, tick)? {
            let mut history = diagnostics::observer(
                Stage::InitialHistory,
                tick,
                resume_history(transaction, campaign, expected, stored, &bytes),
            )?;
            drop(bytes);
            diagnostics::observer(
                Stage::ExtendHistory,
                tick,
                extend_history(
                    transaction,
                    campaign,
                    expected,
                    &mut history,
                    stored
                        .checked_add(1)
                        .ok_or(ObserverEconomyError::TickAbsent)?,
                    tick,
                ),
            )?;
            return Ok(history);
        }
    }
    let (mut history, start) = if reuse {
        let cached = cursor
            .as_ref()
            .ok_or(ObserverEconomyError::InvalidProjection)?;
        storage_witness::verify_prefix(
            transaction,
            campaign,
            cached.history.storage_start,
            cached.completed_tick(),
            cached.history.storage_prefix,
        )?;
        // The outer reader already owns a detached candidate until transaction commit.
        let cached = cursor
            .take()
            .ok_or(ObserverEconomyError::InvalidProjection)?;
        let start = cached
            .completed_tick()
            .checked_add(1)
            .ok_or(ObserverEconomyError::TickAbsent)?;
        (cached.history, start)
    } else {
        (
            diagnostics::observer(Stage::InitialHistory, tick, MaterialHistory::new(expected))?,
            0,
        )
    };
    diagnostics::observer(
        Stage::ExtendHistory,
        tick,
        extend_history(transaction, campaign, expected, &mut history, start, tick),
    )?;
    Ok(history)
}

/// Header reads are safe for preview. Complete material reads are never issued for preview.
pub(crate) fn material_observation(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    tick: u64,
    visibility: ObserverVisibility,
    expected: &EconomicContentHandle,
    cursor: &mut Option<ObserverMaterialCursor>,
) -> Result<MaterialObservation, ObserverEconomyError> {
    if visibility == ObserverVisibility::KnownPreview {
        return Ok(MaterialObservation {
            foundation_digest: michigan_economy::digest_hex(&expected.digest()),
            production: None,
            nominal_world_hash: None,
        });
    }
    let history_timing = Timing::start(Stage::HistoryLoad, tick);
    let history = history_for_read(transaction, campaign, tick, expected, cursor)?;
    drop(history_timing);
    // Authenticate endpoint graph/events before allocating the full current projection.
    // Only the projected staffing accounts survive the endpoint ownership scope.
    let staffing_timing = Timing::start(Stage::Staffing, tick);
    let (staffing_accounts, displayed_close) = diagnostics::observer(
        Stage::Staffing,
        tick,
        authenticated_staffing(transaction, campaign, expected, &history),
    )?;
    drop(staffing_timing);
    let projection_timing = Timing::start(Stage::CurrentProjection, tick);
    let mut production = production_projection::project_economic_current(
        EconomicProjectionView {
            continued: header_continued(transaction, campaign)?,
            ..expected.view()
        },
        expected.material_catalog(),
        history.register(expected),
        history.opening(expected),
        history.receipt(),
        &history.orders,
    )
    .map_err(|error| {
        let _ = diagnostics::projection::<()>(Stage::CurrentProjection, tick, Err(error));
        ObserverEconomyError::InvalidProjection
    })?;
    drop(projection_timing);
    production.staffing_accounts = staffing_accounts;
    let prior_world = history.prior_world;
    if cursor.as_ref().is_none_or(|cached| {
        cached.campaign != campaign
            || cached.admission_digest != expected.digest()
            || cached.completed_tick() <= tick
    }) {
        *cursor = Some(ObserverMaterialCursor {
            campaign,
            admission: expected.downgrade(),
            admission_digest: expected.digest(),
            history,
            displayed_close,
        });
    } else if let Some(high_water) = cursor {
        // The reusable history may be newer than a reopened historical frame.
        high_water.displayed_close = displayed_close;
    }
    Ok(MaterialObservation {
        foundation_digest: michigan_economy::digest_hex(&expected.digest()),
        production: Some(diagnostics::observer(
            Stage::Attribution,
            tick,
            attribute_production(production, expected, visibility, tick),
        )?),
        nominal_world_hash: prior_world.map(|hash| michigan_economy::digest_hex(&hash)),
    })
}

pub(crate) fn production_history(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    tick: u64,
    target: &ProductionHistoryTarget,
    expected: &EconomicContentAdmission,
) -> Result<Vec<ProductionOutputPoint>, ObserverEconomyError> {
    let metadata =
        Metadata::new(expected.view()).map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let process = *metadata
        .processes
        .iter()
        .find(|(id, (site, _, _))| {
            michigan_economy::digest_hex(&id.as_bytes()) == target.process_id
                && michigan_economy::digest_hex(&site.site_id.as_bytes()) == target.site_id
        })
        .map(|(id, _)| id)
        .ok_or(ObserverEconomyError::ProductionHistoryUnavailable)?;
    let start = tick.saturating_sub(babylon_kernel::clock::TICKS_PER_YEAR - 1);
    let (mut history, mut index) =
        if let Some(history) = production_resume(transaction, campaign, expected, start)? {
            let next = history
                .register
                .completed_tick()
                .checked_add(1)
                .ok_or(ObserverEconomyError::TickAbsent)?;
            (history, next)
        } else {
            (MaterialHistory::new(expected)?, 0)
        };
    let mut points = Vec::new();
    while index <= tick {
        for row in material_rows(transaction, campaign, index, tick)? {
            history.append(campaign, expected, index, row)?;
            index = index
                .checked_add(1)
                .ok_or(ObserverEconomyError::TickAbsent)?;
            let period = history.register.completed_tick();
            if period > 0 {
                // Authenticate the whole prefix once, even outside the display window.
                // The shared history append also proves nominal before/after identity
                // and continuity, which the envelope reader alone does not establish.
                authenticate_history_period(transaction, campaign, expected, &history)?;
            }
            if period >= start {
                let projected = sites::project_process(
                    &metadata,
                    &Quantities::new(
                        expected.material_catalog(),
                        history.register(expected).state(),
                        history.receipt.as_ref().map(|(r, _)| r.as_ref()),
                    )
                    .map_err(|_| ObserverEconomyError::InvalidProjection)?,
                    process,
                )
                .map_err(|_| ObserverEconomyError::InvalidProjection)?;
                if projected.output_good_id != target.output_good_id
                    || projected.output_unit_id != target.output_unit_id
                {
                    return Err(ObserverEconomyError::ProductionHistoryUnavailable);
                }
                points.push(ProductionOutputPoint::from_process(period, &projected)?);
            }
        }
    }
    Ok(points)
}

/// A history for the production panel resumed from the checkpoint stored just before its
/// window, when one is stored there. The resumed period is authenticated at once, and its
/// envelope must bind the exact checkpoint adopted; any difference is a refusal.
fn production_resume(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    expected: &EconomicContentAdmission,
    start: u64,
) -> Result<Option<MaterialHistory>, ObserverEconomyError> {
    let Some(before) = start.checked_sub(1).filter(|&before| before >= 2) else {
        return Ok(None);
    };
    let Some((stored, bytes)) = checkpoint_between(transaction, campaign, before, before)? else {
        return Ok(None);
    };
    let history = resume_history(transaction, campaign, expected, stored, &bytes)?;
    drop(bytes);
    let bound =
        authenticate_history_period(transaction, campaign, expected, &history)?.history_checkpoint;
    if history.anchor.map(|anchor| anchor.digest) != bound {
        return Err(ObserverEconomyError::InvalidProjection);
    }
    Ok(Some(history))
}

/// Authenticate the history's current period through the complete single-period reader.
fn authenticate_history_period<'w>(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    expected: &'w EconomicContentAdmission,
    history: &'w MaterialHistory,
) -> Result<StoredMaterialTick<'w>, ObserverEconomyError> {
    let stored = material_runtime::read_observer_material_tick(
        transaction,
        campaign,
        history.register.completed_tick(),
        material_runtime::ObserverReadAuthority {
            scope: expected.foundation_graph().scenario_scope(),
            foundation_digest: expected.digest(),
            components: &expected.component_identity,
            catalog: expected.material_catalog(),
            resolver: expected.stable_resolver(),
        },
        (
            &history.lookup,
            history.lookup_chain,
            [Some(history.register(expected)), history.opening(expected)],
        ),
    )
    .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    if stored.register.as_ref() != history.register(expected)
        || Some(stored.identity.result_world_hash()) != history.prior_world
    {
        return Err(ObserverEconomyError::InvalidProjection);
    }
    Ok(stored)
}

/// Visit consecutive committed graphs once, releasing each graph after its projection.
/// A cold read can resume at the first requested close. Its bound checkpoint and
/// adjacent period are checked by the same reader that authenticates staffing.
pub(crate) fn visit_graph_window(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    expected: &EconomicContentAdmission,
    first: u64,
    last: u64,
    mut project: impl FnMut(&StoredMaterialTick<'_>) -> Result<(), ObserverEconomyError>,
) -> Result<(), ObserverEconomyError> {
    if first == 0 || first > last {
        return Err(ObserverEconomyError::TickAbsent);
    }
    let mut history = history_for_read(transaction, campaign, first, expected, &mut None)?;
    {
        let (current, _) =
            authenticated_history_endpoints(transaction, campaign, expected, &history, None)?;
        project(&current)?;
    }
    let mut period = first;
    while period < last {
        for row in material_rows(transaction, campaign, period + 1, last)? {
            period += 1;
            history.append(campaign, expected, period, row)?;
            let current = authenticate_history_period(transaction, campaign, expected, &history)?;
            project(&current)?;
        }
    }
    Ok(())
}

pub(crate) fn authenticated_history_endpoints<'w>(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    expected: &'w EconomicContentAdmission,
    history: &'w MaterialHistory,
    journal_connection: Option<&Config>,
) -> Result<(StoredMaterialTick<'w>, Option<StoredMaterialTick<'w>>), ObserverEconomyError> {
    let tick = history.register.completed_tick();
    let register = history.register(expected);
    let result_world = history.prior_world;
    let period_receipt = history.receipt.as_ref();
    let (current, previous) = material_runtime::read_observer_material_endpoints(
        transaction,
        campaign,
        tick,
        material_runtime::ObserverReadAuthority {
            scope: expected.foundation_graph().scenario_scope(),
            foundation_digest: expected.digest(),
            components: &expected.component_identity,
            catalog: expected.material_catalog(),
            resolver: expected.stable_resolver(),
        },
        ObserverEndpointLookup {
            opening: &history.lookup,
            current_chain: history.lookup_chain,
            previous_chain: history.previous_lookup_chain,
            registers: [Some(register), history.opening(expected)],
            receipt: history.receipt_witness.as_ref(),
            journal_connection,
        },
    )?;
    if current.register.as_ref() != register
        || Some(current.identity.result_world_hash()) != result_world
        || Some(current.identity.receipt_digest()) != period_receipt.map(|(_, digest)| *digest)
    {
        return Err(ObserverEconomyError::InvalidProjection);
    }
    // A history resumed for this read names one of its two endpoints; the endpoint's
    // authenticated envelope must bind the exact checkpoint the history adopted. An older anchor
    // belongs to a cursor whose resuming read passed this check, and the storage witness has
    // since proved its checkpoint and rows unchanged.
    if let Some(anchor) = history.anchor {
        let bound = if anchor.tick == tick {
            Some(current.history_checkpoint)
        } else if Some(anchor.tick) == tick.checked_sub(1) {
            Some(
                previous
                    .as_ref()
                    .ok_or(ObserverEconomyError::InvalidProjection)?
                    .history_checkpoint,
            )
        } else {
            None
        };
        if bound.is_some_and(|bound| bound != Some(anchor.digest)) {
            return Err(ObserverEconomyError::InvalidProjection);
        }
    }
    let prior_register = if let Some(previous) = &previous {
        if previous.identity.result_world_hash() != current.identity.prior_world_hash() {
            return Err(ObserverEconomyError::InvalidProjection);
        }
        previous.register.as_ref()
    } else {
        expected.initial_register()
    };
    if Some(prior_register) != history.opening(expected) {
        return Err(ObserverEconomyError::InvalidProjection);
    }
    Ok((current, previous))
}

pub(crate) fn committed_receipts(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    tick: u64,
    expected: &EconomicContentHandle,
    cursor: &mut Option<ObserverMaterialCursor>,
    journal_connection: Option<&Config>,
) -> Result<CommittedMaterialReceipts, ObserverEconomyError> {
    let history = Timing::measure(Stage::HistoryLoad, tick, || {
        history_for_read(transaction, campaign, tick, expected, cursor)
    })?;
    let (current, _) = authenticated_history_endpoints(
        transaction,
        campaign,
        expected,
        &history,
        journal_connection,
    )?;
    let identity = current.identity;
    let displayed_close = Some(frame_close(&history, &current)?);
    let result = read_committed_receipts(campaign, tick, expected, &history, &identity)?;
    *cursor = Some(ObserverMaterialCursor {
        campaign,
        admission: expected.downgrade(),
        admission_digest: expected.digest(),
        displayed_close,
        history,
    });
    Ok(result)
}

pub(crate) fn read_committed_receipts(
    campaign: CampaignId,
    tick: u64,
    expected: &EconomicContentAdmission,
    history: &MaterialHistory,
    identity: &babylon_tick::material_replay::IdentifiedMaterialTick,
) -> Result<CommittedMaterialReceipts, ObserverEconomyError> {
    let (receipts, digest) = history
        .receipt
        .as_ref()
        .ok_or(ObserverEconomyError::TickAbsent)?;
    if receipts.resolve_tick != tick || *digest != identity.receipt_digest() {
        return Err(ObserverEconomyError::InvalidProjection);
    }
    let household_contributions =
        household_contributions(history.register(expected), tick)?.to_vec();
    Ok(CommittedMaterialReceipts {
        campaign_id: campaign,
        identity: *identity,
        material_register_bytes: history.register(expected).canonical_bytes().len(),
        receipts: receipts.clone(),
        household_contributions,
    })
}

pub(crate) fn household_contributions(
    register: &MaterialWorldRegister,
    tick: u64,
) -> Result<&[HouseholdContributionReceipt], ObserverEconomyError> {
    let CircuitAccounting::Monetary(economy) = &register.state().accounting else {
        return Ok(&[]);
    };
    let HouseholdTimeAccounting::Modeled(book) = &economy.household_time else {
        return Ok(&[]);
    };
    if book.contributions.iter().any(|row| row.period != tick) {
        return Err(ObserverEconomyError::InvalidProjection);
    }
    Ok(&book.contributions)
}

pub(crate) fn committed_observation(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    tick: u64,
    expected: &EconomicContentHandle,
    cursor: &mut Option<ObserverMaterialCursor>,
) -> Result<(MaterialObservation, CommittedMaterialReceipts), ObserverEconomyError> {
    if tick == 0 {
        return Err(ObserverEconomyError::TickAbsent);
    }
    let history_timing = Timing::start(Stage::HistoryLoad, tick);
    let history = history_for_read(transaction, campaign, tick, expected, cursor)?;
    drop(history_timing);
    let staffing_timing = Timing::start(Stage::Staffing, tick);
    let (current, previous) =
        authenticated_history_endpoints(transaction, campaign, expected, &history, None)?;
    let identity = current.identity;
    let staffing = project_authenticated_staffing(expected, &history, &current, previous.as_ref())?;
    drop(previous);
    let displayed_close = Some(frame_close(&history, &current)?);
    drop(staffing_timing);
    let projection_timing = Timing::start(Stage::CurrentProjection, tick);
    let mut production = production_projection::project_economic_current(
        EconomicProjectionView {
            continued: header_continued(transaction, campaign)?,
            ..expected.view()
        },
        expected.material_catalog(),
        history.register(expected),
        history.opening(expected),
        history.receipt(),
        &history.orders,
    )
    .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    drop(projection_timing);
    production.staffing_accounts = staffing;
    let production =
        attribute_production(production, expected, ObserverVisibility::FullObserver, tick)?;
    let observation = MaterialObservation {
        foundation_digest: michigan_economy::digest_hex(&expected.digest()),
        production: Some(production),
        nominal_world_hash: history
            .prior_world
            .map(|hash| michigan_economy::digest_hex(&hash)),
    };
    let accounting = read_committed_receipts(campaign, tick, expected, &history, &identity)?;
    *cursor = Some(ObserverMaterialCursor {
        campaign,
        admission: expected.downgrade(),
        admission_digest: expected.digest(),
        displayed_close,
        history,
    });
    Ok((observation, accounting))
}

fn frame_close(
    history: &MaterialHistory,
    current: &StoredMaterialTick<'_>,
) -> Result<ObserverFrameClose, ObserverEconomyError> {
    let MaterialRegisterBoundary::Period(register) = &history.register else {
        return Err(ObserverEconomyError::InvalidProjection);
    };
    Ok(ObserverFrameClose {
        register: register.clone(),
        identity: current.identity,
        orders: CompanyOrders::read(current.graph.node_view().node_f64)?,
        opening: history
            .opening
            .clone()
            .ok_or(ObserverEconomyError::InvalidProjection)?,
        receipts: history
            .receipt
            .as_ref()
            .ok_or(ObserverEconomyError::InvalidProjection)?
            .0
            .clone(),
    })
}

fn authenticated_staffing(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    expected: &EconomicContentAdmission,
    history: &MaterialHistory,
) -> Result<(Vec<ProductionStaffingAccount>, Option<ObserverFrameClose>), ObserverEconomyError> {
    let register = history.register(expected);
    let tick = register.completed_tick();
    if tick == 0 {
        return staffing::project_staffing_accounts(
            expected.staffing(),
            expected.foundation_graph().into(),
            register,
            None,
            &[],
            None,
        )
        .map(|staffing| (staffing, None))
        .map_err(|error| {
            let _ = diagnostics::projection::<()>(Stage::Staffing, tick, Err(error));
            ObserverEconomyError::InvalidProjection
        });
    }
    let (current, previous) =
        authenticated_history_endpoints(transaction, campaign, expected, history, None)?;
    let staffing = project_authenticated_staffing(expected, history, &current, previous.as_ref())?;
    Ok((staffing, Some(frame_close(history, &current)?)))
}

pub(crate) fn project_authenticated_staffing(
    expected: &EconomicContentAdmission,
    history: &MaterialHistory,
    current: &StoredMaterialTick<'_>,
    previous: Option<&StoredMaterialTick<'_>>,
) -> Result<Vec<ProductionStaffingAccount>, ObserverEconomyError> {
    let register = history.register(expected);
    let period_receipt = history.receipt.as_ref();
    let tick = register.completed_tick();
    let prior_graph = previous.map_or_else(
        || expected.foundation_graph().into(),
        |row| row.graph.node_view(),
    );
    staffing::project_staffing_accounts(
        expected.staffing(),
        current.graph.node_view(),
        register,
        Some(prior_graph),
        &current.events,
        period_receipt.map(|(rows, _)| rows.as_ref()),
    )
    .map_err(|error| {
        let _ = diagnostics::projection::<()>(Stage::Staffing, tick, Err(error));
        ObserverEconomyError::InvalidProjection
    })
}

pub(crate) fn attribute_production(
    mut production: ProductionSnapshot,
    expected: &EconomicContentAdmission,
    visibility: ObserverVisibility,
    tick: u64,
) -> Result<ProductionSnapshot, ObserverEconomyError> {
    crate::production_projection::context::attach_observed_context(
        expected.view(),
        visibility,
        &mut production,
    )
    .map_err(|error| {
        let _ = diagnostics::projection::<()>(Stage::Attribution, tick, Err(error));
        ObserverEconomyError::InvalidProjection
    })?;
    Ok(production)
}

/// A focused selected-site projection avoids constructing a national display snapshot.
pub(crate) fn site_financial_statements(
    transaction: &mut impl GenericClient,
    campaign: CampaignId,
    tick: u64,
    expected: &EconomicContentAdmission,
    site: SiteId,
) -> Result<SiteFinancialStatements, SiteStatementsError> {
    if !expected
        .view()
        .opening
        .sites
        .iter()
        .any(|row| row.site_id == site)
    {
        return Err(SiteStatementsError::SiteAbsent);
    }
    let history = history_for_read(transaction, campaign, tick, expected, &mut None)?;
    let identity = if tick == 0 {
        None
    } else {
        let (current, _) =
            authenticated_history_endpoints(transaction, campaign, expected, &history, None)?;
        read_committed_receipts(campaign, tick, expected, &history, &current.identity)?;
        Some(current.identity)
    };
    let register = history.register(expected);
    if register.completed_tick() != tick {
        return Err(SiteStatementsError::PeriodMismatch);
    }
    let books = site_financial_statements::project(
        site,
        history.opening(expected).map(MaterialWorldRegister::state),
        register.state(),
        history.receipt().map(|(r, _)| r),
    )?;
    Ok(SiteFinancialStatements {
        campaign_id: campaign,
        site_id: site,
        resolve_tick: tick,
        foundation_digest: expected.digest(),
        nominal_world_hash: identity.map(|r| r.result_world_hash()),
        tick_content_hash: identity.map(|r| *r.tick_content_hash().as_bytes()),
        receipt_digest: identity.map(|r| r.receipt_digest()),
        books,
    })
}

#[cfg(test)]
mod opening_controls {
    use super::*;
    use crate::michigan_content::MichiganContentPreset;
    use uuid::Uuid;

    fn fixture() -> (CampaignId, EconomicContentHandle, ObserverMaterialCursor) {
        let foundation = MichiganContentPreset::FourWeekStandard
            .create_foundation(&crate::test_support::catalog())
            .expect("the authored catalog builds the foundation");
        let owner = EconomicContentHandle::new(
            EconomicContentAdmission::from_foundation(foundation)
                .expect("the foundation admits the derived value"),
        );
        let campaign = CampaignId::from_uuid(Uuid::from_u128(0x342_000));
        let cursor = ObserverMaterialCursor {
            campaign,
            admission: owner.downgrade(),
            admission_digest: owner.digest(),
            displayed_close: None,
            history: MaterialHistory::new(&owner)
                .expect("the constructor accepts the authored fixture arguments"),
        };
        (campaign, owner, cursor)
    }

    #[test]
    fn opening_borrows_the_authenticated_owner_without_another_register() {
        let (campaign, owner, cursor) = fixture();
        assert!(cursor.current_register().is_none());
        let digest = cursor
            .with_opening_register(campaign, |register| {
                assert!(std::ptr::eq(register, owner.initial_register()));
                assert_eq!(register.completed_tick(), 0);
                register.digest()
            })
            .expect("the fixture builder accepts the authored options");
        assert_eq!(digest, owner.initial_register().digest());
        assert_eq!(owner.strong_count(), 1);
    }

    #[test]
    fn opening_borrow_refuses_another_campaign_digest_or_expired_owner() {
        let (campaign, owner, mut cursor) = fixture();
        let other = CampaignId::from_uuid(Uuid::from_u128(0x342_999));
        assert!(cursor.with_opening_register(other, |_| ()).is_err());
        cursor.admission_digest[0] ^= 1;
        assert!(cursor.with_opening_register(campaign, |_| ()).is_err());
        cursor.admission_digest = owner.digest();
        drop(owner);
        assert!(cursor.with_opening_register(campaign, |_| ()).is_err());
    }

    #[test]
    fn opening_foundations_preserve_distinct_admitted_component_identities() {
        let (campaign, owner, cursor) = fixture();
        let identity = cursor
            .opening_foundations(campaign)
            .expect("the fixture call `opening_foundations` succeeds for the authored inputs");
        assert_eq!(identity.material_foundation_sha256, owner.digest());
        assert_eq!(identity.graph_foundation_sha256, owner.graph_digest);
        assert_ne!(
            identity.material_foundation_sha256,
            identity.graph_foundation_sha256
        );
        assert_eq!(owner.strong_count(), 1);
    }

    #[test]
    fn opening_foundations_refuse_changed_or_released_admission_and_period_cursors() {
        let (campaign, owner, mut cursor) = fixture();
        let other = CampaignId::from_uuid(Uuid::from_u128(0x342_999));
        assert!(cursor.opening_foundations(other).is_err());
        cursor.admission_digest[0] ^= 1;
        assert!(cursor.opening_foundations(campaign).is_err());
        cursor.admission_digest = owner.digest();
        cursor.history.register =
            MaterialRegisterBoundary::Period(PeriodRegister::new(owner.initial_register().clone()));
        assert!(cursor.opening_foundations(campaign).is_err());
        cursor.history.register = MaterialRegisterBoundary::Foundation;
        drop(owner);
        assert!(cursor.opening_foundations(campaign).is_err());
    }
}
