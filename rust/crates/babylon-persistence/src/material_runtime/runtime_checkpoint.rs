//! Owned checkpoint and organizer witnesses shared by Open and Archive admission.
use super::{
    CampaignId, CapturedMaterialTick, GenericClient, MaterialComponentIdentity,
    MaterialReadAuthority, MaterialRuntimeError, MaterialWorldRegister, OrderedPracticeActionBatch,
    StoredMaterialTick, StoredTickReadSource,
};
use crate::material_storage::DecodedPeriodLookup;
use crate::organizer_archive::CapturedOrganizerProjection;
use crate::organizer_runtime::CapturedOrganizerCommand;
use crate::production_projection::diagnostics::{Stage, Timing};
use babylon_practice_contract::OrganizerPeriodJournalEntries;
use babylon_practice_contract::{OrganizerConfig, OrganizerState};
use postgres::Row;
use std::borrow::Cow;
use std::thread;

pub(super) struct CapturedRuntimeCheckpoint {
    campaign: CampaignId,
    tick: u64,
    current: CapturedMaterialTick,
    prior: Option<CapturedMaterialTick>,
    lookup: Vec<Row>,
    acts: CapturedActs,
}

impl CapturedRuntimeCheckpoint {
    pub(super) const fn tick(&self) -> u64 {
        self.tick
    }

    pub(super) fn capture(
        client: &mut impl GenericClient,
        campaign: CampaignId,
        tick: u64,
    ) -> Result<Self, MaterialRuntimeError> {
        let tick_sql = i64::try_from(tick).map_err(|_| MaterialRuntimeError::Bounds)?;
        let current =
            CapturedMaterialTick::capture(client, StoredTickReadSource::Runtime, campaign, tick)?;
        let prior = if tick > 1 {
            Some(CapturedMaterialTick::capture(
                client,
                StoredTickReadSource::Runtime,
                campaign,
                tick - 1,
            )?)
        } else {
            None
        };
        let lookup =
            super::capture_material_lookup(client, StoredTickReadSource::Runtime, campaign, tick)?;
        let actions = client.query_opt("SELECT layout_version,action_batch_digest,exact_action_batch_bytes FROM babylon_state.tick_action_batch_v1 WHERE campaign_id=$1::uuid AND resolve_tick=$2", &[campaign.as_uuid(), &tick_sql])?.ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
        let command = crate::organizer_runtime::capture_pending(client, campaign, tick)?;
        let projection = crate::organizer_archive::capture_projection(client, campaign, tick)?;
        Ok(Self {
            campaign,
            tick,
            current,
            prior,
            lookup,
            acts: CapturedActs {
                actions,
                command,
                projection,
            },
        })
    }

    /// Proves the period after the one before it. The large books of the one are let go before the other's are read,
    /// which suits a reader that works while a game is played.
    pub(super) fn admit(
        self,
        authority: MaterialReadAuthority<'_, '_>,
    ) -> Result<StoredMaterialTick<'static>, MaterialRuntimeError> {
        let (campaign, tick) = (self.campaign, self.tick);
        let (lookup, prior_lookup) =
            super::admit_archive_lookup(self.lookup, tick, authority.opening)?;
        let prior = self
            .prior
            .map(|prior| organizer_of_prior(prior, (campaign, tick - 1), authority, prior_lookup))
            .transpose()?;
        let stored = admit_current(self.current, (campaign, tick), authority, lookup)?;
        self.acts.admit(tick, stored, prior, authority)
    }

    /// The same proofs, both periods at once: for a game that is opening, where somebody waits and nothing else needs
    /// the memory yet.
    pub(super) fn admit_at_once(
        self,
        authority: MaterialReadAuthority<'_, '_>,
    ) -> Result<StoredMaterialTick<'static>, MaterialRuntimeError> {
        let (campaign, tick) = (self.campaign, self.tick);
        let (lookup, prior_lookup) =
            super::admit_archive_lookup(self.lookup, tick, authority.opening)?;
        let (prior, current) = (self.prior, self.current);
        let (prior, stored) = thread::scope(|scope| {
            let prior = prior.map(|prior| {
                scope.spawn(move || {
                    organizer_of_prior(prior, (campaign, tick - 1), authority, prior_lookup)
                })
            });
            let stored = admit_current(current, (campaign, tick), authority, lookup);
            let prior = prior.map(|work| {
                work.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            });
            (prior.transpose(), stored)
        });
        // The earlier period's refusal comes first, as where one is proved after the other.
        let (prior, stored) = (prior?, stored?);
        self.acts.admit(tick, stored, prior, authority)
    }
}

/// What the organizer was before a period: all that its proof needs of the period before.
type PriorOrganizer = (Option<OrganizerConfig>, Option<OrganizerState>);

/// Authenticates the whole earlier period and retains only the small organizer input. Its decoded graph and register
/// are released with this call.
fn organizer_of_prior(
    prior: CapturedMaterialTick,
    (campaign, tick): (CampaignId, u64),
    authority: MaterialReadAuthority<'_, '_>,
    lookup: Option<DecodedPeriodLookup>,
) -> Result<PriorOrganizer, MaterialRuntimeError> {
    let _prior_timing = Timing::start(Stage::ArchivePriorCheckpoint, tick);
    let prior = prior.admit(
        campaign,
        tick,
        authority,
        lookup.ok_or(MaterialRuntimeError::InvalidCheckpoint)?,
    )?;
    authority.components.validate_sections(&prior.sections)?;
    if prior.identity.foundation_digest() != authority.foundation_digest {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    Ok((
        prior.register.organizer_config().cloned(),
        prior.register.organizer_state().cloned(),
    ))
}

fn admit_current<'w>(
    current: CapturedMaterialTick,
    (campaign, tick): (CampaignId, u64),
    authority: MaterialReadAuthority<'_, 'w>,
    lookup: DecodedPeriodLookup,
) -> Result<StoredMaterialTick<'w>, MaterialRuntimeError> {
    let _current_timing = Timing::start(Stage::ArchiveCurrentCheckpoint, tick);
    current.admit(campaign, tick, authority, lookup)
}

/// What the organizer did in a period, as it is stored beside the books.
struct CapturedActs {
    actions: Row,
    command: CapturedOrganizerCommand,
    projection: CapturedOrganizerProjection,
}

impl CapturedActs {
    /// Proves the acts against the period's own books and the organizer that the period before left.
    fn admit(
        self,
        tick: u64,
        stored: StoredMaterialTick<'_>,
        prior: Option<PriorOrganizer>,
        authority: MaterialReadAuthority<'_, '_>,
    ) -> Result<StoredMaterialTick<'static>, MaterialRuntimeError> {
        let validation_timing = Timing::start(Stage::ArchiveOrganizerValidation, tick);
        if stored.identity.foundation_digest() != authority.foundation_digest {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        authority.components.validate_sections(&stored.sections)?;
        let accepted = admit_actions(
            authority.components,
            tick,
            &stored.register,
            prior,
            self.command,
        )?;
        authority.components.validate_actions(
            tick,
            self.actions.try_get(0)?,
            self.actions.try_get::<_, &[u8]>(1)?,
            self.actions.try_get::<_, &[u8]>(2)?,
            accepted.as_ref(),
        )?;
        self.projection.validate(&stored.register)?;
        drop(validation_timing);
        // Cold callers supply no borrowed state/receipt witness. Keep the owned
        // complete proof for runtime restore; Archive can then release that proof.
        Ok(StoredMaterialTick {
            identity: stored.identity,
            envelope: stored.envelope,
            graph: stored.graph,
            material: stored.material,
            sections: stored.sections,
            register: Cow::Owned(stored.register.into_owned()),
            events: stored.events,
            closed_fund: stored.closed_fund,
            lookup_identity: stored.lookup_identity,
            lookup_chain: stored.lookup_chain,
            history_checkpoint: stored.history_checkpoint,
        })
    }
}

fn admit_actions(
    components: &MaterialComponentIdentity,
    tick: u64,
    register: &MaterialWorldRegister,
    prior: Option<PriorOrganizer>,
    command: CapturedOrganizerCommand,
) -> Result<Option<OrderedPracticeActionBatch>, MaterialRuntimeError> {
    let Some(config) = register.organizer_config() else {
        return Ok(None);
    };
    let prior_state = if let Some((prior_config, prior_state)) = prior {
        if prior_config.as_ref() != Some(config) {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        prior_state.ok_or(MaterialRuntimeError::InvalidCheckpoint)?
    } else {
        babylon_practice_contract::initial_organizer_state(config)
            .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?
    };
    let command = command.admit()?;
    if command.as_ref().is_some_and(|(_, consumed)| {
        consumed.and_then(|period| u64::try_from(period).ok()) != Some(tick)
    }) {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    let commitment = command.as_ref().map(|(commitment, _)| commitment);
    let receipt = register
        .organizer_journal()
        .and_then(|journal| {
            journal
                .periods
                .iter()
                .flat_map(OrganizerPeriodJournalEntries::receipts)
                .find(|row| row.actor_id == config.controlled_actor_id && row.period == tick)
        })
        .ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
    if receipt.commitment_id != commitment.map(|input| input.commitment_id) {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    babylon_practice_contract::organizer_action_batch(
        config,
        &prior_state,
        commitment,
        components.session_id().clone(),
    )
    .map(Some)
    .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)
}
