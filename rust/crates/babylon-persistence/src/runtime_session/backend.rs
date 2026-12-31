//! Explicit New/Open admission reuses the single durable material runtime.

use crate::material_runtime::decision_host::DecisionHost;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_tick::material_replay::IdentifiedMaterialTick;
use postgres::{Config, NoTls};

use super::OrganizerCommand;
use super::OrganizerCommitment;
use super::OrganizerPreview;
use super::OrganizerSnapshot;
use super::RuntimeAdvanceStage;
use super::{
    RuntimeSessionErrorCode, RuntimeSessionPreset, RuntimeSessionTail, RuntimeSessionTarget,
    SessionBackend,
};
use crate::economic_catalog::{CapturedEconomicCatalog, EconomicCatalogError, ModRules};
use crate::economic_content::EconomicContentAdmission;
use crate::identity::CampaignId;
use crate::material_runtime;
use crate::material_runtime::MaterialRuntimeFoundation;
use crate::material_runtime::{
    CapturedMaterialFoundation, DurableMaterialRuntime, FoundationReadSource, MaterialRuntimeError,
};
use crate::michigan_content::{MichiganContentPreset, FIXED_SEED};
use crate::michigan_economy;
use crate::michigan_material::MichiganMaterialCatalog;
use crate::observer_reader::SavedViews;
use crate::organizer_archive::ClosedPeriodPages;
use crate::rebuild_turn::PlayedTurn;
use crate::MichiganDefinesError;
use babylon_kernel::clock::CampaignDuration;
use babylon_kernel::replay::ReplaySeed;
use babylon_kernel::replay::ReplaySessionId;
use babylon_tick::material_replay::MaterialReplayError;
use postgres::Row;
use std::path::Path;
use std::thread;

pub(super) struct DurableBackend {
    config: Config,
    campaign: CampaignId,
    runtime: DurableMaterialRuntime,
    tail: RuntimeSessionTail,
    closed: Option<ClosedPeriodPages>,
}
impl SessionBackend for DurableBackend {
    fn duration(&self) -> CampaignDuration {
        self.runtime.session().duration()
    }
    fn continued(&self) -> bool {
        self.runtime.session().continued()
    }
    fn seed(&self) -> i64 {
        self.runtime.session().rng_seed().get()
    }
    fn has_organizer(&self) -> bool {
        self.runtime.has_organizer()
    }
    fn organizer_status(&self) -> Result<OrganizerSnapshot, RuntimeSessionErrorCode> {
        self.runtime.organizer_snapshot()
    }
    fn organizer_preview(
        &self,
        command: &OrganizerCommand,
    ) -> Result<OrganizerPreview, RuntimeSessionErrorCode> {
        self.runtime.preview_organizer_command(command)
    }
    fn organizer_submit(
        &self,
        command: &OrganizerCommand,
    ) -> Result<OrganizerCommitment, RuntimeSessionErrorCode> {
        self.runtime.submit_organizer_command(command)
    }
    fn organizer_withdraw(
        &self,
        commitment_id: &[u8; 32],
    ) -> Result<OrganizerCommitment, RuntimeSessionErrorCode> {
        self.runtime.withdraw_organizer_command(commitment_id)
    }
    fn tail(&self) -> RuntimeSessionTail {
        self.tail.clone()
    }
    fn advance(
        &mut self,
        expected: &RuntimeSessionTail,
        progress: &mut dyn FnMut(RuntimeAdvanceStage),
    ) -> Result<RuntimeSessionTail, RuntimeSessionErrorCode> {
        if expected != &self.tail || durable_tail(&self.config, self.campaign)? != self.tail {
            return Err(RuntimeSessionErrorCode::StaleExpectedTail);
        }
        // While it lives, the publisher of the economic records starts no rebuild beside the turn (ADR465).
        let _played = PlayedTurn::begin(&self.config);
        progress(RuntimeAdvanceStage::PreparingCommitments);
        let actions = self
            .runtime
            .next_action_batch()
            .map_err(|error| advance_error(&error))?;
        let receipt = self
            .runtime
            .advance_and_commit_with_progress(&mut CollectingSink::default(), &actions, progress)
            .map_err(|error| advance_error(&error))?;
        self.tail = RuntimeSessionTail {
            resolve_tick: receipt.resolve_tick(),
            tick_content_hash: Some(michigan_economy::digest_hex(
                receipt.tick_content_hash().as_bytes(),
            )),
            world_hash: Some(michigan_economy::digest_hex(&receipt.result_world_hash())),
        };
        // Pages that can't be drawn from here are read from the database, so nothing stops play.
        self.closed = ClosedPeriodPages::of(
            receipt.resolve_tick(),
            *receipt.tick_content_hash().as_bytes(),
            self.runtime.session().material(),
        )
        .ok();
        Ok(self.tail.clone())
    }
    fn closed_period(&mut self) -> Option<ClosedPeriodPages> {
        self.closed.take()
    }
    fn continue_campaign(
        &mut self,
        expected: &RuntimeSessionTail,
    ) -> Result<RuntimeSessionTail, RuntimeSessionErrorCode> {
        if expected != &self.tail || durable_tail(&self.config, self.campaign)? != self.tail {
            return Err(RuntimeSessionErrorCode::StaleExpectedTail);
        }
        self.runtime
            .continue_past_final_period()
            .map_err(|error| match error {
                MaterialRuntimeError::Bounds
                | MaterialRuntimeError::Replay(MaterialReplayError::Horizon) => {
                    RuntimeSessionErrorCode::InvalidRequest
                }
                error => advance_error(&error),
            })?;
        Ok(self.tail.clone())
    }
}

pub(crate) fn advance_error(error: &MaterialRuntimeError) -> RuntimeSessionErrorCode {
    // Operator diagnostics only: retain the safe database cause before the
    // protocol maps it to a deliberately bounded refusal code.
    if std::env::var("BABYLON_TIMINGS").as_deref() == Ok("1") {
        match error {
            MaterialRuntimeError::Graph(crate::RustPersistenceRuntimeError::Database {
                operation,
                diagnostic,
            }) => eprintln!(
                "babylon-session advance_refused operation={operation:?} sqlstate={:?}",
                diagnostic.as_ref().and_then(crate::PostgresDiagnostic::sqlstate)
            ),
            MaterialRuntimeError::Database(error)
            | MaterialRuntimeError::DatabaseLockRefused(error)
            | MaterialRuntimeError::DatabaseStatementCanceled(error) => eprintln!(
                "babylon-session advance_refused operation=\"material runtime advance\" sqlstate={:?}",
                crate::PostgresDiagnostic::capture(error).sqlstate()
            ),
            _ => {}
        }
    }
    match error {
        MaterialRuntimeError::Replay(MaterialReplayError::Horizon) => {
            RuntimeSessionErrorCode::HorizonComplete
        }
        MaterialRuntimeError::DatabaseLockRefused(_) => RuntimeSessionErrorCode::StorageBusy,
        MaterialRuntimeError::DatabaseStatementCanceled(_) => {
            RuntimeSessionErrorCode::StorageCanceled
        }
        MaterialRuntimeError::TailConflict => RuntimeSessionErrorCode::StaleExpectedTail,
        _ => RuntimeSessionErrorCode::CommitRefused,
    }
}

fn durable_tail(
    config: &Config,
    campaign: CampaignId,
) -> Result<RuntimeSessionTail, RuntimeSessionErrorCode> {
    let bounded = crate::material_runtime::bounded_material_writer_config(config)
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    let mut client = bounded
        .connect(NoTls)
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    let row = client.query_opt("SELECT c.resolve_tick, c.tick_content_hash, m.identity_bytes FROM babylon_state.tick_commit c LEFT JOIN babylon_state.material_tick_v3 m ON m.campaign_id=c.campaign_id AND m.resolve_tick=c.resolve_tick WHERE c.campaign_id = $1 ORDER BY c.resolve_tick DESC LIMIT 1", &[campaign.as_uuid()]).map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    match row {
        None => Ok(RuntimeSessionTail {
            resolve_tick: 0,
            tick_content_hash: None,
            world_hash: None,
        }),
        Some(row) => {
            let tick: i64 = row
                .try_get(0)
                .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
            let hash: Vec<u8> = row
                .try_get(1)
                .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
            let identity_bytes: Option<Vec<u8>> = row
                .try_get(2)
                .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
            committed_tail(tick, &hash, identity_bytes.as_deref())
        }
    }
}

fn committed_tail(
    tick: i64,
    hash: &[u8],
    identity_bytes: Option<&[u8]>,
) -> Result<RuntimeSessionTail, RuntimeSessionErrorCode> {
    if tick <= 0 || hash.len() != 32 {
        return Err(RuntimeSessionErrorCode::StorageRefused);
    }
    let identity = IdentifiedMaterialTick::decode(
        identity_bytes.ok_or(RuntimeSessionErrorCode::StorageRefused)?,
    )
    .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    if u64::try_from(tick).ok() != Some(identity.resolve_tick())
        || hash != identity.tick_content_hash().as_bytes()
    {
        return Err(RuntimeSessionErrorCode::StorageRefused);
    }
    Ok(RuntimeSessionTail {
        resolve_tick: identity.resolve_tick(),
        tick_content_hash: Some(michigan_economy::digest_hex(hash)),
        world_hash: Some(michigan_economy::digest_hex(&identity.result_world_hash())),
    })
}

#[cfg(test)]
#[test]
fn committed_tail_requires_the_marker_identity_pair() {
    let mut bytes = b"babylon.material-tick-content.v3\0".to_vec();
    bytes.extend_from_slice(&3_u32.to_be_bytes());
    bytes.extend_from_slice(&1_u64.to_be_bytes());
    for index in 1..=7_u8 {
        bytes.extend_from_slice(&[index; 32]);
    }
    let hash = babylon_kernel::content_digest::sha256_of(&bytes);
    let tail = committed_tail(1, &hash, Some(&bytes)).expect("canonical identity and marker agree");
    assert_eq!(
        tail.world_hash,
        Some(michigan_economy::digest_hex(&[6; 32]))
    );
    assert!(
        committed_tail(2, &hash, Some(&bytes)).is_err(),
        "foreign tick refuses"
    );
    assert!(
        committed_tail(1, &[9; 32], Some(&bytes)).is_err(),
        "foreign marker refuses"
    );
    assert!(
        committed_tail(1, &hash, None).is_err(),
        "missing identity refuses"
    );
    bytes[50] ^= 1;
    assert!(
        committed_tail(1, &hash, Some(&bytes)).is_err(),
        "changed identity refuses"
    );
}

pub(super) fn open(
    config: &Config,
    target: &RuntimeSessionTarget,
    defines_path: &Path,
    mods_path: Option<&Path>,
) -> Result<(DurableBackend, String), RuntimeSessionErrorCode> {
    let campaign = target.campaign()?;
    crate::postgres_catalog::validate_connection_target(config)
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    // It checks the whole layout of the store before it writes a thing, so a check before it would only cost its time.
    crate::install_reader_role(config).map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    crate::observer_reader::provision_observer_role(config)
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    // The model's file is 2 GB, and reading it for its digest takes twelve seconds, so it's read beside the game.
    let decision = thread::spawn(DecisionHost::open);
    let runtime = match target {
        RuntimeSessionTarget::Open { .. } => {
            DurableMaterialRuntime::open_with_foundation_admission(
                config,
                campaign,
                |snapshot| capture_runtime_content(snapshot, campaign),
                |captured, header| admit_runtime_content(captured, &header),
            )
        }
        RuntimeSessionTarget::New { preset, seed, .. } => {
            let seed = seed.map_or(FIXED_SEED, ReplaySeed::new);
            let foundation = new_foundation(*preset, defines_path, mods_path, campaign, seed)?;
            DurableMaterialRuntime::create_new(config, campaign, foundation)
        }
    };
    let mut runtime = runtime.map_err(|error| match error {
        MaterialRuntimeError::AlreadyExists => RuntimeSessionErrorCode::CampaignAlreadyExists,
        MaterialRuntimeError::MissingCampaign => RuntimeSessionErrorCode::CampaignAbsent,
        MaterialRuntimeError::LegacyCampaign | MaterialRuntimeError::FoundationMismatch => {
            RuntimeSessionErrorCode::ScenarioMismatch
        }
        _ => RuntimeSessionErrorCode::StorageRefused,
    })?;
    runtime.set_decision_host(decision.join().unwrap_or_default());
    runtime.store_own_records(config);
    runtime.make_own_views(SavedViews::of_player());
    let foundation_digest = michigan_economy::digest_hex(&runtime.session().foundation_digest());
    let tail = durable_tail(config, campaign)?;
    let admitted_tail = RuntimeSessionTail {
        resolve_tick: runtime.session().completed_tick(),
        tick_content_hash: runtime
            .tail()
            .map(|identity| michigan_economy::digest_hex(identity.tick_content_hash().as_bytes())),
        world_hash: runtime
            .tail()
            .map(|identity| michigan_economy::digest_hex(&identity.result_world_hash())),
    };
    if tail != admitted_tail {
        return Err(RuntimeSessionErrorCode::StorageRefused);
    }
    Ok((
        DurableBackend {
            config: config.clone(),
            campaign,
            runtime,
            tail,
            closed: None,
        },
        foundation_digest,
    ))
}

/// The country a national preset founds, captured; none for the other presets. A new national game
/// plays the adjusted country on the twelve trades (PER-371); the observer-only national economy
/// stays the shipped ten-trade world. The class game is the game with the class hypergraph on (ADR342).
/// A national game adds the mod rules after its shipped rules; the observer-only economy takes none.
fn national_catalog(
    preset: RuntimeSessionPreset,
    campaign: CampaignId,
    mods: &ModRules,
) -> Option<Result<CapturedEconomicCatalog, EconomicCatalogError>> {
    match preset {
        RuntimeSessionPreset::NationalWorld => Some(
            CapturedEconomicCatalog::capture_national_campaign_with_mods(
                crate::economic_catalog::national_game_catalog_input(),
                campaign,
                mods,
            ),
        ),
        RuntimeSessionPreset::NationalWorldClasses => Some(
            crate::economic_catalog::national_class_game_catalog_input().and_then(|input| {
                CapturedEconomicCatalog::capture_national_campaign_with_mods(input, campaign, mods)
            }),
        ),
        RuntimeSessionPreset::NationalEconomy => Some(CapturedEconomicCatalog::capture(
            crate::economic_catalog::national_catalog_input(),
            None,
        )),
        _ => None,
    }
}

/// The rules and figures a new national game takes from the mods folder, read once here. The other
/// presets read no mods folder.
fn new_game_mods(
    preset: RuntimeSessionPreset,
    mods_path: Option<&Path>,
) -> Result<ModRules, RuntimeSessionErrorCode> {
    match (preset, mods_path) {
        (
            RuntimeSessionPreset::NationalWorld | RuntimeSessionPreset::NationalWorldClasses,
            Some(path),
        ) => ModRules::read_folder(path).map_err(|error| {
            eprintln!("Mods folder refused: {error}");
            RuntimeSessionErrorCode::ScenarioMismatch
        }),
        _ => Ok(ModRules::none()),
    }
}

fn new_foundation(
    preset: RuntimeSessionPreset,
    defines_path: &Path,
    mods_path: Option<&Path>,
    campaign: CampaignId,
    seed: ReplaySeed,
) -> Result<MaterialRuntimeFoundation, RuntimeSessionErrorCode> {
    let mods = new_game_mods(preset, mods_path)?;
    for file in mods.files() {
        eprintln!(
            "New national game adds the rules of mod file {}",
            file.name()
        );
    }
    for file in mods.figures() {
        eprintln!(
            "New national game takes the figures of mod file {}",
            file.name()
        );
    }
    let national = national_catalog(preset, campaign, &mods);
    if let Some(captured) = national {
        let captured = captured.map_err(|error| {
            eprintln!("National source admission refused: {error}");
            RuntimeSessionErrorCode::ScenarioMismatch
        })?;
        return captured
            .create_foundation(
                ReplaySessionId::try_from("national-world")
                    .map_err(|_| RuntimeSessionErrorCode::ScenarioMismatch)?,
                seed,
            )
            .map_err(|error| {
                eprintln!("National foundation refused: {error}");
                RuntimeSessionErrorCode::ScenarioMismatch
            });
    }
    let delivery = preset
        .delivery()
        .ok_or(RuntimeSessionErrorCode::ScenarioMismatch)?;
    // Only Michigan controls consume this mutable New-only parameter file.
    // Open and national New use their explicit captured-source paths.
    let catalog =
        MichiganMaterialCatalog::load_for_preset(defines_path, delivery).map_err(|error| {
            eprintln!("{error}");
            match error {
                MichiganDefinesError::Read(_) => RuntimeSessionErrorCode::DefinesMissing,
                MichiganDefinesError::TooLarge => RuntimeSessionErrorCode::DefinesTooLarge,
                MichiganDefinesError::Toml(_) | MichiganDefinesError::Utf8(_) => {
                    RuntimeSessionErrorCode::DefinesMalformed
                }
                _ => RuntimeSessionErrorCode::DefinesInvalid,
            }
        })?;
    MichiganContentPreset::new_campaign(delivery)
        .create_seeded_foundation(&catalog, campaign, seed)
        .map_err(|_| RuntimeSessionErrorCode::ScenarioMismatch)
}

fn capture_runtime_content(
    client: &mut impl postgres::GenericClient,
    campaign: CampaignId,
) -> Result<(CapturedMaterialFoundation, Row), MaterialRuntimeError> {
    let row = client.query_opt("SELECT f.preset_id,f.duration_kind,f.final_period,f.content_sha256,f.foundation_sha256,g.foundation_sha256 AS graph_sha256,pg_catalog.sha256(g.content_bundle_bytes) AS source_sha256 FROM babylon_state.material_campaign_foundation_v3 f JOIN babylon_state.campaign_foundation g USING(campaign_id) WHERE campaign_id=$1::uuid", &[campaign.as_uuid()])?.ok_or(MaterialRuntimeError::MissingCampaign)?;
    let expected = row
        .try_get::<_, &[u8]>("foundation_sha256")?
        .try_into()
        .map_err(|_| MaterialRuntimeError::FoundationMismatch)?;
    let captured = material_runtime::capture_material_foundation_components(
        client,
        campaign,
        expected,
        FoundationReadSource::Runtime,
    )?;
    Ok((captured, row))
}

fn admit_runtime_content(
    captured: CapturedMaterialFoundation,
    row: &Row,
) -> Result<MaterialRuntimeFoundation, MaterialRuntimeError> {
    let id: &str = row.try_get(0)?;
    let duration = crate::material_runtime::read_duration(row)
        .map_err(|_| MaterialRuntimeError::FoundationMismatch)?;
    let rebuilt = captured.admit()?;
    let admitted = EconomicContentAdmission::from_foundation(rebuilt)
        .map_err(|_| MaterialRuntimeError::FoundationMismatch)?;
    if admitted.preset_id() != id {
        return Err(MaterialRuntimeError::FoundationMismatch);
    }
    admitted
        .validate_header(
            duration,
            false,
            row.try_get("content_sha256")?,
            row.try_get("foundation_sha256")?,
            0,
        )
        .map_err(|_| MaterialRuntimeError::FoundationMismatch)?;
    admitted
        .validate_graph(row.try_get("graph_sha256")?, row.try_get("source_sha256")?)
        .map_err(|_| MaterialRuntimeError::FoundationMismatch)?;
    Ok(admitted.into_foundation())
}

#[cfg(test)]
mod defines_tests {
    use super::*;
    use uuid::Uuid;
    #[test]
    fn national_economy_new_founds_the_full_observer_company_world() {
        let foundation = new_foundation(
            RuntimeSessionPreset::NationalEconomy,
            Path::new("/unused-michigan-defines"),
            None,
            CampaignId::from_uuid(Uuid::from_u128(31)),
            FIXED_SEED,
        )
        .expect("national observer sources admit a new economic foundation");
        let graph = foundation.graph_foundation();
        let source = graph
            .content_bundle()
            .economic_catalog()
            .expect("captured national economy");
        assert_eq!(graph.rng_seed(), ReplaySeed::new(319));
        assert_eq!(source.compiler_version(), "national-world-v12");
        assert_eq!(
            source
                .national_companies()
                .expect("national company roster")
                .companies
                .len(),
            99
        );
        assert!(source.organizer_config().is_none());
        assert!(source.city_pd_config().is_none());
        assert!(foundation.initial_register().organizer_state().is_none());
        assert!(foundation.initial_register().city_pd().is_none());
    }

    /// A new national game is the adjusted country: the game's input, with the campaign's organizer.
    /// The capture is read, not founded: the foundation of this country takes minutes.
    #[test]
    fn national_world_new_captures_the_adjusted_country() {
        use crate::economic_catalog::SourceArtifactKind;
        let captured = national_catalog(
            RuntimeSessionPreset::NationalWorld,
            CampaignId::from_uuid(Uuid::from_u128(31)),
            &ModRules::none(),
        )
        .expect("a national preset")
        .expect("the game's sources admit");
        assert_eq!(captured.compiler_version(), "national-world-v13");
        let kind = SourceArtifactKind::NationalGamePolicy;
        let game = crate::economic_catalog::national_game_catalog_input();
        let asked = game
            .sources
            .iter()
            .find(|source| source.kind() == kind)
            .expect("the game's defines");
        assert_eq!(captured.source(kind), Some(asked.bytes()));
        let text = std::str::from_utf8(asked.bytes()).expect("the defines are text");
        assert!(
            text.ends_with(
                "\n[economy_adjustment]\nenabled = true\npay_fight_weighings = true\nmember_dues = true\n"
            )
        );
        assert!(captured.organizer_config().is_some());
        assert_eq!(
            captured.view().duration,
            babylon_kernel::clock::CampaignDuration::Finite { final_period: 260 },
            "the game ends after period 260 (ADR341 D3)"
        );
        assert!(national_catalog(
            RuntimeSessionPreset::Standard,
            CampaignId::from_uuid(Uuid::from_u128(31)),
            &ModRules::none(),
        )
        .is_none());
    }

    /// A new class game is the game with the class hypergraph of ADR342 switched on: the class game's input,
    /// stored under the game's own preset, so every reader of a national game opens it. The capture is read,
    /// not founded.
    #[test]
    fn national_world_classes_new_captures_the_game_with_the_class_hypergraph() {
        use crate::economic_catalog::SourceArtifactKind;
        let campaign = CampaignId::from_uuid(Uuid::from_u128(31));
        let captured = national_catalog(
            RuntimeSessionPreset::NationalWorldClasses,
            campaign,
            &ModRules::none(),
        )
        .expect("a national preset")
        .expect("the class game's sources admit");
        let game = national_catalog(
            RuntimeSessionPreset::NationalWorld,
            campaign,
            &ModRules::none(),
        )
        .expect("a national preset")
        .expect("the game's sources admit");
        assert_eq!(captured.compiler_version(), game.compiler_version());
        assert_eq!(captured.view().preset_id, "national-world");
        assert_eq!(captured.view().duration, game.view().duration);
        assert!(captured.organizer_config().is_some());
        let kind = SourceArtifactKind::NationalGamePolicy;
        let asked = crate::economic_catalog::national_class_game_catalog_input()
            .expect("the class game's input");
        let asked = asked
            .sources
            .iter()
            .find(|source| source.kind() == kind)
            .expect("the class game's defines");
        assert_eq!(captured.source(kind), Some(asked.bytes()));
        let text = std::str::from_utf8(asked.bytes()).expect("the defines are text");
        // The game switches the class hypergraph on itself (the Director's card of 2026-12-12), so the class
        // game is the game.
        assert!(
            text.starts_with("[class_hypergraph]\nenabled = true\n")
                || text.contains("\n[class_hypergraph]\nenabled = true\n")
        );
        assert_eq!(captured.digest(), game.digest());
    }

    /// A new national game reads the mods folder once and captures its rules after the shipped ones;
    /// the observer presets read no mods folder. The capture is read, not founded.
    #[test]
    fn national_world_new_captures_the_mods_folder_rules() {
        use crate::economic_catalog::SourceArtifactKind;
        let folder =
            std::env::temp_dir().join(format!("babylon-new-game-mods-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the fixture folder is creatable");
        let rule = crate::economic_catalog::rule_pack_tests::MOD_RULE;
        std::fs::write(folder.join("organization-period.bsl"), rule).expect("the mod file");
        let mods = new_game_mods(RuntimeSessionPreset::NationalWorld, Some(&folder))
            .expect("the folder reads");
        let observer = new_game_mods(RuntimeSessionPreset::NationalEconomy, Some(&folder))
            .expect("the observer reads no folder");
        std::fs::remove_dir_all(&folder).expect("the fixture folder is removable");
        assert_eq!(mods.files().len(), 1);
        assert!(observer.is_empty());
        let campaign = CampaignId::from_uuid(Uuid::from_u128(31));
        let captured = national_catalog(RuntimeSessionPreset::NationalWorld, campaign, &mods)
            .expect("a national preset")
            .expect("the game's sources and the mod admit");
        let rules = captured
            .source(SourceArtifactKind::Rules)
            .expect("the captured rule pack");
        let tail = format!("\n; mod organization-period.bsl\n{rule}");
        assert!(
            rules.ends_with(tail.as_bytes()),
            "the pack ends with the mod file"
        );
    }

    #[test]
    fn statewide_new_requires_qualified_sources_before_storage_admission() {
        use super::super::RuntimeSessionPreset;
        let directory =
            std::env::temp_dir().join(format!("babylon-statewide-defines-{}", std::process::id()));
        std::fs::create_dir(&directory).expect("the fixture directory is creatable");
        let path = directory.join("defines.toml");
        let manifest = directory.join("statewide-sources.json");
        std::fs::write(
            &path,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../content/scenarios/michigan/defines.toml"
            )),
        )
        .expect("the fixture sink accepts the authored bytes");
        for preset in [
            RuntimeSessionPreset::StatewideBaseline,
            RuntimeSessionPreset::StatewideFreightConstraint,
            RuntimeSessionPreset::StatewidePackagingShortage,
            RuntimeSessionPreset::StatewideBoth,
            RuntimeSessionPreset::StatewideMaintenanceBaseline,
            RuntimeSessionPreset::StatewideMaintenanceLaborShortage,
            RuntimeSessionPreset::StatewideMaintenancePartsShortage,
            RuntimeSessionPreset::StatewideMaintenanceBoth,
        ] {
            let campaign = CampaignId::from_uuid(Uuid::from_u128(31));
            assert!(matches!(
                new_foundation(preset, &path, None, campaign, FIXED_SEED),
                Err(RuntimeSessionErrorCode::DefinesMissing)
            ));
            std::fs::write(&manifest, b"{}").expect("the fixture sink accepts the authored bytes");
            assert!(matches!(
                new_foundation(preset, &path, None, campaign, FIXED_SEED),
                Err(RuntimeSessionErrorCode::DefinesInvalid)
            ));
            std::fs::remove_file(&manifest).expect("the fixture file exists before removal");
        }
        std::fs::remove_file(&path).expect("the fixture file exists before removal");
        std::fs::remove_dir(&directory).expect("the fixture directory exists before removal");
    }
    #[test]
    fn michigan_new_captures_changed_parameters_and_refuses_missing_or_malformed_sources() {
        let path =
            std::env::temp_dir().join(format!("babylon-defines-{}.toml", std::process::id()));
        let preset = super::super::RuntimeSessionPreset::Standard;
        let campaign = CampaignId::from_uuid(Uuid::from_u128(17));
        assert!(matches!(
            new_foundation(preset, &path, None, campaign, FIXED_SEED),
            Err(RuntimeSessionErrorCode::DefinesMissing)
        ));
        let source = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../content/scenarios/michigan/defines.toml"
        ));
        std::fs::write(&path, source).expect("the fixture sink accepts the authored bytes");
        let first = new_foundation(preset, &path, None, campaign, FIXED_SEED)
            .expect("the fixture call `new_foundation` succeeds for the authored inputs");
        std::fs::write(
            &path,
            source.replace(
                "WORK_HOURS_PER_PERSON_WEEK = 40",
                "WORK_HOURS_PER_PERSON_WEEK = 45",
            ),
        )
        .expect("the fixture sink accepts the authored bytes");
        let second = new_foundation(preset, &path, None, campaign, FIXED_SEED)
            .expect("the fixture call `new_foundation` succeeds for the authored inputs");
        assert_ne!(first.digest(), second.digest());
        assert_ne!(
            first.initial_register().canonical_bytes(),
            second.initial_register().canonical_bytes()
        );
        std::fs::write(&path, "malformed = [")
            .expect("the fixture sink accepts the authored bytes");
        assert!(matches!(
            new_foundation(preset, &path, None, campaign, FIXED_SEED),
            Err(RuntimeSessionErrorCode::DefinesMalformed)
        ));
        std::fs::remove_file(path).expect("the fixture file exists before removal");
    }

    #[test]
    fn action_batch_tail_conflict_requires_current_state() {
        assert_eq!(
            advance_error(&MaterialRuntimeError::TailConflict),
            RuntimeSessionErrorCode::StaleExpectedTail
        );
    }

    #[test]
    fn action_batch_corruption_and_bounds_are_commit_failures_not_ruling_refusals() {
        for error in [
            MaterialRuntimeError::OrganizerStorage,
            MaterialRuntimeError::Bounds,
        ] {
            assert_eq!(
                advance_error(&error),
                RuntimeSessionErrorCode::CommitRefused
            );
        }
    }
}
