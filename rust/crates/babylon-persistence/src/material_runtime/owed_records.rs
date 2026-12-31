//! The closed periods of a save, read back for the records that its game still owed when it was stopped dead (ADR465 R7).
use super::{
    CampaignId, CapturedMaterialTick, MaterialComponentIdentity, MaterialReadAuthority,
    MaterialRuntimeError, MaterialRuntimeFoundation, StoredTickReadSource,
};
use crate::material_storage::OpeningRegister;
use babylon_graph::stable_element::StableElementResolver;
use babylon_material_circuit::MaterialCatalog;
use babylon_tick::material_replay::IdentifiedMaterialTick;
use babylon_tick::material_world::{MaterialReceiptHandle, MaterialWorldRegister};
use postgres::{Config, IsolationLevel, NoTls};

/// Reads the campaign's periods from its save, with all that proves them.
pub(crate) struct StoredPeriods {
    config: Config,
    campaign: CampaignId,
    founding: [u8; 32],
    components: MaterialComponentIdentity,
    opening: OpeningRegister,
    resolver: StableElementResolver,
}

/// The world at the end of a period, and what happened in it.
pub(crate) struct StoredPeriod {
    pub(crate) identity: IdentifiedMaterialTick,
    pub(crate) register: MaterialWorldRegister,
    pub(crate) receipts: MaterialReceiptHandle,
}

impl StoredPeriods {
    pub(super) fn of(
        config: &Config,
        campaign: CampaignId,
        foundation: &MaterialRuntimeFoundation,
        opening: &OpeningRegister,
    ) -> Self {
        Self {
            config: config.clone(),
            campaign,
            founding: foundation.digest(),
            components: MaterialComponentIdentity::from_foundation(&foundation.graph_foundation),
            opening: opening.clone(),
            resolver: foundation.graph.stable_resolver().clone(),
        }
    }

    pub(crate) const fn campaign(&self) -> CampaignId {
        self.campaign
    }

    /// The world that the first period began from.
    /// # Errors
    /// Refuses an opening that isn't the catalog's.
    pub(crate) fn opening(
        &self,
        catalog: &MaterialCatalog,
    ) -> Result<MaterialWorldRegister, MaterialRuntimeError> {
        Ok(MaterialWorldRegister::decode_external_with_resolver(
            catalog,
            self.opening.canonical_bytes().to_vec(),
            &self.resolver,
        )?)
    }

    /// A closed period, proved as an opened game proves the one it goes on from.
    /// # Errors
    /// Refuses a period that isn't in the save, or not as it was committed.
    pub(crate) fn period(
        &self,
        catalog: &MaterialCatalog,
        tick: u64,
    ) -> Result<StoredPeriod, MaterialRuntimeError> {
        let mut client = self.config.connect(NoTls)?;
        let mut save = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()?;
        let source = StoredTickReadSource::Runtime;
        let captured = CapturedMaterialTick::capture(&mut save, source, self.campaign, tick)?;
        let lookup =
            super::read_material_lookup(&mut save, source, self.campaign, tick, &self.opening)?;
        save.commit()?;
        let mut receipts = None;
        let stored = captured.admit_giving(
            self.campaign,
            tick,
            MaterialReadAuthority::cold(
                self.resolver.scenario_scope(),
                self.founding,
                &self.components,
                &self.opening,
                catalog,
                &self.resolver,
            ),
            lookup,
            |proved| receipts = Some(proved),
        )?;
        if stored.identity.foundation_digest() != self.founding {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        self.components.validate_sections(&stored.sections)?;
        Ok(StoredPeriod {
            identity: stored.identity,
            register: stored.register.into_owned(),
            receipts: receipts.ok_or(MaterialRuntimeError::InvalidCheckpoint)?,
        })
    }
}
