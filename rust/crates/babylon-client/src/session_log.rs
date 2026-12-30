//! Scoped observer telemetry through the existing Bevy tracing subscriber.
//! Requests are intentions; applied state and durable progress are separate
//! records. No raw transport errors, credentials, economic rows or stale IDs
//! enter this stream. Camera checkpoints are bounded, never raw input events.

use crate::navigation::Workspace;
use bevy::prelude::*;

use crate::atlas::CountyAtlas;
use crate::campaign_browser::CampaignBrowserCommand;
use crate::campaign_browser::ComparisonSection;
use crate::map::SelectedCounty;
use crate::navigation::{
    Navigation, NavigationSnapshot, Overlay, Popover, PopoverKind, Screen, TitleMenu,
};
use crate::observer::{ObservationContext, ObserverSession, Perspective, SessionPhase};
use crate::observer_audio::ObserverAudioSettings;
use crate::observer_io::ObserverSet;
use crate::observer_map3d::ObserverMapCamera;
use crate::observer_ui::NetworkSector;
use crate::observer_ui::RoadLayer;
use crate::observer_ui::{ObserverCommand, ObserverFeedback, ObserverFrame, ObserverUiState};
use crate::production::ProductionReadingSection;
use crate::production::{ProductionCamera, ProductionCommand, ProductionNavigation};
use crate::ui::dossier_card::DossierFetchError;
use crate::ui::dossier_card::{
    ActiveCountyDossier, DossierCampaignId, DossierFetchState, DossierPageView, DossierRefresh,
    SubjectPageRequest,
};

macro_rules! scoped_info {
    ($session:expr, $($fields:tt)*) => {
        bevy::log::info!(target: "session",
            campaign = %$session.campaign.as_uuid(),
            viewed_period = $session.viewed_tick,
            durable_period = $session.durable_tick,
            perspective = $session.context().perspective.label(),
            generation = $session.generation,
            $($fields)*)
    };
}

/// Records scoped observer requests, installed state, and durable progress.
pub struct SessionLogPlugin;

impl Plugin for SessionLogPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SubjectPageRequest>()
            .add_message::<ObserverCommand>()
            .add_message::<ProductionCommand>()
            .add_message::<CampaignBrowserCommand>()
            .add_systems(
                Update,
                log_requests
                    .after(ObserverSet::Input)
                    .before(ObserverSet::Receive)
                    .run_if(resource_exists::<ObserverSession>),
            )
            .add_systems(
                Update,
                (
                    log_session,
                    log_feedback,
                    log_presentation,
                    log_dossier,
                    log_camera,
                )
                    .chain()
                    .after(ObserverSet::Paint)
                    .run_if(resource_exists::<ObserverSession>),
            );
    }
}

fn observer_command_name(command: ObserverCommand) -> &'static str {
    match command {
        ObserverCommand::NewOrganizerCampaign => "new_organizer_campaign",
        ObserverCommand::NewNationalCampaign => "new_national_campaign",
        ObserverCommand::NewNationalEconomyCampaign => "new_national_economy_campaign",
        ObserverCommand::TogglePlay => "toggle_play",
        ObserverCommand::Step => "step",
        ObserverCommand::Speed => "speed",
        ObserverCommand::Perspective => "perspective",
        ObserverCommand::PreviousPeriod => "previous_period",
        ObserverCommand::NextPeriod => "next_period",
        ObserverCommand::Live => "live",
        ObserverCommand::Lens(_) => "lens",
        ObserverCommand::Workforce(_) => "modeled_workforce_lens",
        ObserverCommand::MaterialLens(_) => "material_lens",
        ObserverCommand::CycleGood(_) => "cycle_good",
        ObserverCommand::Archive => "archive",
        ObserverCommand::Menu => "menu",
        ObserverCommand::ObserverCampaigns => "observer_campaigns",
        ObserverCommand::NewCampaign => "new_campaign",
        ObserverCommand::NewStatewideBaselineCampaign => "new_statewide_baseline",
        ObserverCommand::NewStatewideFreightConstraintCampaign => {
            "new_statewide_freight_constraint"
        }
        ObserverCommand::NewStatewidePackagingShortageCampaign => {
            "new_statewide_packaging_shortage"
        }
        ObserverCommand::NewStatewideBothCampaign => "new_statewide_both",
        ObserverCommand::NewStatewideMaintenanceBaselineCampaign => {
            "new_statewide_maintenance_baseline"
        }
        ObserverCommand::NewStatewideMaintenanceLaborShortageCampaign => {
            "new_statewide_maintenance_labor_shortage"
        }
        ObserverCommand::NewStatewideMaintenancePartsShortageCampaign => {
            "new_statewide_maintenance_parts_shortage"
        }
        ObserverCommand::NewStatewideMaintenanceBothCampaign => "new_statewide_maintenance_both",
        ObserverCommand::NewDelayedCampaign => "new_delayed_campaign",
        ObserverCommand::NewSharedFreightAmpleCampaign => "new_shared_freight_ample_campaign",
        ObserverCommand::NewSharedFreightConstrainedCampaign => {
            "new_shared_freight_constrained_campaign"
        }
        ObserverCommand::ReopenCampaign => "reopen_campaign",
        ObserverCommand::Quit => "quit",
        ObserverCommand::KeepPlaying => "keep_playing",
        ObserverCommand::UiScale => "ui_scale",
        ObserverCommand::ReducedMotion => "reduced_motion",
        ObserverCommand::MusicVolume => "music_volume",
        ObserverCommand::EffectsVolume => "effects_volume",
        ObserverCommand::MusicTrack => "music_track",
        ObserverCommand::History => "history",
        ObserverCommand::StopOnDelivery => "stop_on_delivery",
        ObserverCommand::Disclosure(PopoverKind::TimeControls) => "time_controls",
        ObserverCommand::Disclosure(PopoverKind::LensPicker) => "lens_controls",
        ObserverCommand::Evidence => "evidence",
        ObserverCommand::EconomicDetails => "economic_details",
        ObserverCommand::Money => "money_flows",
        ObserverCommand::Relationships => "relationships",
        ObserverCommand::Readiness => "readiness_lens",
        ObserverCommand::Soil => "soil_lens",
        ObserverCommand::Classes => "classes_open",
        ObserverCommand::Circulation => "circulation_open",
        ObserverCommand::Market => "market_open",
        ObserverCommand::CountyWeb => "county_web_open",
        ObserverCommand::OpenState(_) => "state_open",
        ObserverCommand::OpenSelectedState => "selected_state_open",
        ObserverCommand::WholeCountry => "whole_country",
        ObserverCommand::NetworkSector(_) => "network_sector",
        ObserverCommand::RoadLayer(RoadLayer::EconomyNetwork) => "economy_network",
        ObserverCommand::RoadLayer(RoadLayer::SelectedPaths) => "selected_paths_layer",
        ObserverCommand::RoadLayer(RoadLayer::CapturedRoads) => "captured_roads_layer",
    }
}

fn log_requests(
    session: Res<ObserverSession>,
    mut observer: MessageReader<ObserverCommand>,
    mut production: MessageReader<ProductionCommand>,
    mut browser: MessageReader<CampaignBrowserCommand>,
    mut subjects: MessageReader<SubjectPageRequest>,
) {
    for _ in subjects.read() {
        scoped_info!(
            session,
            command = "archive_subject",
            "observer command requested"
        );
    }
    for command in observer.read() {
        scoped_info!(
            session,
            command = observer_command_name(*command),
            "observer command requested"
        );
    }
    for command in production.read() {
        // Select can contain a stale or undisclosed site. Only the applied
        // projection below is permitted to log a validated subject identity.
        let name = match command {
            ProductionCommand::Open => "production_open",
            ProductionCommand::Map => "map_open",
            ProductionCommand::Flat => "production_flat",
            ProductionCommand::Back => "production_back",
            ProductionCommand::Details => "production_details",
            ProductionCommand::Reading(_) => "production_reading_section",
            ProductionCommand::Select { .. } => "production_select",
            ProductionCommand::Focus { .. } => "production_focus",
            ProductionCommand::Page { .. } => "production_page",
            ProductionCommand::Process { .. } => "production_process",
            ProductionCommand::ResidentReceipt { .. } => "resident_food_receipt",
            ProductionCommand::Household { .. } => "production_household",
        };
        scoped_info!(session, command = name, "observer command requested");
    }
    for command in browser.read() {
        let name = match command {
            CampaignBrowserCommand::Previous => "campaign_previous",
            CampaignBrowserCommand::Next => "campaign_next",
            CampaignBrowserCommand::Open => "campaign_open",
            CampaignBrowserCommand::Compare => "campaign_compare",
            CampaignBrowserCommand::ComparisonSection(section) => match section {
                ComparisonSection::Cohorts => "comparison_cohorts",
                ComparisonSection::SharedFreight => "comparison_freight",
                ComparisonSection::CampaignTotals => "comparison_totals",
            },
            CampaignBrowserCommand::CloseComparison => "comparison_close",
            CampaignBrowserCommand::Refresh => "campaign_refresh",
            CampaignBrowserCommand::Save(_) => "campaign_row",
        };
        scoped_info!(session, command = name, "observer command requested");
    }
}

#[derive(PartialEq)]
struct SessionSnapshot {
    context: ObservationContext,
    durable: u64,
    archive: u64,
    phase: SessionPhase,
    playing: bool,
    speed: f64,
    failed: bool,
}

fn log_session(session: Res<ObserverSession>, mut last: Local<Option<SessionSnapshot>>) {
    let next = SessionSnapshot {
        context: session.context(),
        durable: session.durable_tick,
        archive: session.archive_verified_tick,
        phase: session.phase,
        playing: session.playing,
        speed: session.periods_per_second,
        failed: session.error.is_some(),
    };
    if last.as_ref() == Some(&next) {
        return;
    }
    if let Some(previous) = last.as_ref() {
        if previous.context.campaign == next.context.campaign && next.durable > previous.durable {
            scoped_info!(
                session,
                previous_period = previous.durable,
                "observer durable progress acknowledged"
            );
        }
    }
    scoped_info!(session, phase = ?next.phase, playing = next.playing,
        speed = next.speed, archive_processed_period = next.archive, failed = next.failed,
        "observer session applied");
    *last = Some(next);
}

fn log_feedback(
    session: Res<ObserverSession>,
    feedback: Option<Res<ObserverFeedback>>,
    mut last_revision: Local<u64>,
) {
    let Some(feedback) = feedback else {
        return;
    };
    if feedback.revision == *last_revision {
        return;
    }
    *last_revision = feedback.revision;
    // Feedback reasons are static control-availability text, never row labels
    // or transport errors. Revisions preserve distinct repeated denied clicks.
    if let Some(reason) = feedback.message {
        scoped_info!(session, reason, "observer command rejected");
    }
}

#[derive(PartialEq)]
// These are independent applied controls, not mutually exclusive session states.
#[allow(
    clippy::struct_excessive_bools,
    reason = "the struct mirrors the authored flag schema"
)]
struct PresentationSnapshot {
    network_layer: RoadLayer,
    network_sector: NetworkSector,
    perspective: Perspective,
    lens: String,
    view: Workspace,
    flat: bool,
    details: bool,
    reading_section: ProductionReadingSection,
    disclosure: &'static str,
    evidence: bool,
    economic_details: bool,
    site: Option<String>,
    county: Option<String>,
    archive: bool,
    menu: bool,
    splash: bool,
    history: bool,
    comparison: bool,
    reduced_motion: bool,
    stop_on_delivery: bool,
    ui_scale: f32,
    audio: Option<(f32, f32, usize)>,
}

/// The words the log prints for the four mode fields it kept from the old shell.
///
/// The names and values of these output fields are the log's contract. The state tree answers
/// where the player is; this function says what each field read at that position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ModeWords {
    /// The menu is up: the opening screens, the title, and a game with an overlay.
    menu: bool,
    /// The splash is up: the warning and the introduction.
    splash: bool,
    /// The title shows the comparison.
    comparison: bool,
    /// The popover over the live world.
    disclosure: &'static str,
}

/// The words the log prints at `position`.
fn mode_words(position: NavigationSnapshot) -> ModeWords {
    let menu = match position.screen() {
        Screen::Warning | Screen::Intro => true,
        Screen::Title => position.title_page() != Some(TitleMenu::Comparison),
        Screen::InGame => position.overlay() != Some(Overlay::None),
    };
    ModeWords {
        menu,
        splash: matches!(position.screen(), Screen::Warning | Screen::Intro),
        comparison: position.title_page() == Some(TitleMenu::Comparison),
        disclosure: match position.popover() {
            Some(Popover::TimeControls) => "time",
            Some(Popover::LensPicker) => "lens",
            Some(Popover::InterfaceTour) => "tour",
            Some(Popover::None) | None => "none",
        },
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "`log_presentation` declares each Bevy parameter explicitly"
)]
fn log_presentation(
    session: Res<ObserverSession>,
    frame: Option<Res<ObserverFrame>>,
    ui: Option<Res<ObserverUiState>>,
    navigation: Option<Res<ProductionNavigation>>,
    audio: Option<Res<ObserverAudioSettings>>,
    scale: Option<Res<UiScale>>,
    selected: Option<Res<SelectedCounty>>,
    atlas: Option<Res<CountyAtlas>>,
    position: Navigation,
    mut last: Local<Option<PresentationSnapshot>>,
) {
    let Some(ui) = ui else {
        return;
    };
    if last.is_some()
        && !session.is_changed()
        && !ui.is_changed()
        && !position.is_changed()
        && !frame.as_ref().is_some_and(DetectChanges::is_changed)
        && !navigation.as_ref().is_some_and(DetectChanges::is_changed)
        && !audio.as_ref().is_some_and(DetectChanges::is_changed)
        && !scale.as_ref().is_some_and(DetectChanges::is_changed)
        && !selected.as_ref().is_some_and(DetectChanges::is_changed)
    {
        return;
    }
    let snapshot = frame.as_ref().and_then(|frame| frame.for_session(&session));
    let site = if session.context().perspective == Perspective::FullObserver {
        snapshot
            .and_then(|snapshot| snapshot.production.as_ref())
            .and_then(|production| {
                let selected = navigation.as_ref()?.selected_site.as_ref()?;
                production
                    .sites
                    .iter()
                    .find(|site| &site.id == selected)
                    .map(|site| site.id.clone())
            })
    } else {
        None
    };
    let county = selected.as_ref().and_then(|selected| {
        atlas
            .as_ref()?
            .county(selected.0?)
            .map(|county| county.fips.to_owned())
    });
    let words = mode_words(position.snapshot());
    let next = PresentationSnapshot {
        perspective: session.context().perspective,
        network_layer: ui.road_layer,
        network_sector: ui.network_sector,
        lens: ui.lens.label_for_log(snapshot),
        // Outside a game the log names the map, as it did when the view was a resource.
        view: position.workspace().unwrap_or_default(),
        flat: navigation
            .as_ref()
            .is_some_and(|navigation| navigation.flat),
        details: position.shows_readings(),
        reading_section: navigation
            .as_ref()
            .map(|navigation| navigation.reading_section)
            .unwrap_or_default(),
        disclosure: words.disclosure,
        evidence: ui.evidence_open,
        economic_details: ui.economic_details_open,
        site,
        county,
        archive: position.shows_dossier(),
        menu: words.menu,
        splash: words.splash,
        history: position.shows_history(),
        comparison: words.comparison,
        reduced_motion: ui.reduced_motion,
        stop_on_delivery: ui.stop_on_delivery,
        ui_scale: scale.as_ref().map_or(1.0, |scale| scale.0),
        audio: audio
            .as_ref()
            .map(|audio| (audio.music_volume, audio.effects_volume, audio.track)),
    };
    if last.as_ref() == Some(&next) {
        return;
    }
    scoped_info!(session, lens = %next.lens, network_layer = ?next.network_layer, network_sector = ?next.network_sector, view = ?next.view, flat = next.flat,
        details = next.details, reading_section = ?next.reading_section, disclosure = next.disclosure, evidence = next.evidence, economic_details = next.economic_details,
        selected_site = next.site.as_deref().unwrap_or("none_or_undisclosed"),
        county = next.county.as_deref().unwrap_or("none"), archive = next.archive,
        menu = next.menu, splash = next.splash, history = next.history,
        comparison = next.comparison, reduced_motion = next.reduced_motion,
        stop_on_delivery = next.stop_on_delivery, ui_scale = %next.ui_scale,
        music_volume = next.audio.map(|audio| audio.0),
        effects_volume = next.audio.map(|audio| audio.1),
        track = next.audio.map(|audio| audio.2), "observer presentation applied");
    *last = Some(next);
}

#[derive(PartialEq)]
struct DossierSnapshot {
    context: ObservationContext,
    county: Option<String>,
    subject: Option<String>,
    content_tick: Option<u64>,
    verified_tick: Option<u64>,
    status: &'static str,
    page: &'static str,
}
#[allow(
    clippy::too_many_arguments,
    reason = "`log_dossier` takes every authored field explicitly"
)]
fn log_dossier(
    session: Res<ObserverSession>,
    projection: Option<Res<ActiveCountyDossier>>,
    fetch: Option<Res<DossierFetchState>>,
    campaign: Option<Res<DossierCampaignId>>,
    selected: Option<Res<SelectedCounty>>,
    atlas: Option<Res<CountyAtlas>>,
    view: Option<Res<DossierPageView>>,
    frame: Option<Res<ObserverFrame>>,
    refresh: Option<Res<DossierRefresh>>,
    mut last: Local<Option<DossierSnapshot>>,
) {
    let Some(fetch) = fetch else {
        return;
    };
    if last.is_some()
        && !session.is_changed()
        && !fetch.is_changed()
        && !selected.as_ref().is_some_and(DetectChanges::is_changed)
        && !campaign.as_ref().is_some_and(DetectChanges::is_changed)
        && !view.as_ref().is_some_and(DetectChanges::is_changed)
        && !projection.as_ref().is_some_and(DetectChanges::is_changed)
        && !frame.as_ref().is_some_and(DetectChanges::is_changed)
        && !refresh.as_ref().is_some_and(DetectChanges::is_changed)
    {
        return;
    }
    let county = selected
        .as_ref()
        .and_then(|selected| atlas.as_ref()?.county(selected.0?));
    let card = projection.as_ref().and_then(|projection| {
        if !matches!(*fetch, DossierFetchState::Idle) || campaign.as_ref()?.0 != session.campaign {
            return None;
        }
        projection.for_observer(
            &session,
            frame.as_ref()?,
            refresh.as_ref()?.0,
            county.as_ref()?.fips,
        )
    });
    let status = match (&*fetch, card) {
        (DossierFetchState::Idle, Some(read)) => match &read.state {
            babylon_persistence::archive_revision::ArchiveDossierState::Ready { .. } => "ready",
            babylon_persistence::archive_revision::ArchiveDossierState::Pending { .. } => "pending",
            babylon_persistence::archive_revision::ArchiveDossierState::Unavailable(_) => {
                "unavailable"
            }
        },
        (DossierFetchState::Idle, None) => "empty",
        (DossierFetchState::InFlight { .. }, _) => "reading",
        (DossierFetchState::WaitingForObservation, _) => "waiting_for_observation",
        (DossierFetchState::Failed(DossierFetchError::ReaderAbsent(_)), _) => "reader_unavailable",
        (DossierFetchState::Failed(_), _) => "read_failed",
    };
    let next = DossierSnapshot {
        context: session.context(),
        county: card
            .and(county.as_ref())
            .map(|county| county.fips.to_owned()),
        // A requested identity is not itself a disclosure. Only a witnessed
        // retained page authorizes a subject identity in the applied log.
        subject: card
            .filter(|read| crate::dossier::retained_page(read).is_some())
            .map(|read| format!("{}:{}", read.subject.kind().as_str(), read.subject.id())),
        content_tick: card
            .and_then(crate::dossier::retained_page)
            .map(|page| page.content_source.tick()),
        verified_tick: card.and_then(crate::dossier::verified_tick),
        status,
        page: if view
            .as_deref()
            .is_some_and(|view| matches!(view, DossierPageView::Subject(_)))
        {
            "subject"
        } else {
            "county"
        },
    };
    if last.as_ref() == Some(&next) {
        return;
    }
    scoped_info!(
        session,
        county = next.county.as_deref().unwrap_or("none"),
        subject = next.subject.as_deref().unwrap_or("none"),
        content_tick = next.content_tick,
        verified_tick = next.verified_tick,
        status = next.status,
        page = next.page,
        "observer archive applied"
    );
    *last = Some(next);
}

#[derive(Clone, Copy, PartialEq)]
struct CameraPose {
    position: Vec3,
    rotation: Quat,
    kind: &'static str,
    lens: f32,
    aspect_or_width: f32,
}
impl CameraPose {
    fn from_components(transform: &Transform, projection: &Projection) -> Self {
        let (kind, lens, aspect_or_width) = match projection {
            Projection::Perspective(perspective) => {
                ("perspective", perspective.fov, perspective.aspect_ratio)
            }
            Projection::Orthographic(orthographic) => (
                "orthographic",
                orthographic.scale,
                orthographic.area.width(),
            ),
            Projection::Custom(_) => ("custom", 0.0, 0.0),
        };
        Self {
            position: transform.translation,
            rotation: transform.rotation,
            kind,
            lens,
            aspect_or_width,
        }
    }
}

#[derive(Default)]
struct CameraCheckpoint {
    observed: Option<CameraPose>,
    emitted: Option<CameraPose>,
    emitted_at: f64,
    moved_at: f64,
    settled: bool,
}
impl CameraCheckpoint {
    fn sample(&mut self, pose: CameraPose, now: f64) -> Option<bool> {
        if self.observed != Some(pose) {
            self.observed = Some(pose);
            self.moved_at = now;
            self.settled = false;
        }
        let settled = now - self.moved_at >= 0.15;
        if self.emitted.is_some() && now - self.emitted_at < 0.5 {
            return None;
        }
        if self.emitted == Some(pose) && (self.settled || !settled) {
            return None;
        }
        self.emitted = Some(pose);
        self.emitted_at = now;
        self.settled = settled;
        Some(settled)
    }
}

type CameraReadings<'w, 's> = Query<
    'w,
    's,
    (
        &'static Camera,
        &'static Transform,
        &'static Projection,
        Option<&'static ObserverMapCamera>,
        Option<&'static ProductionCamera>,
    ),
>;

fn log_camera(
    session: Res<ObserverSession>,
    position: Navigation,
    time: Option<Res<Time<Real>>>,
    cameras: CameraReadings,
    mut checkpoint: Local<CameraCheckpoint>,
) {
    let Some(time) = time else {
        return;
    };
    if !position.world_live() {
        return;
    }
    let view = position.workspace().unwrap_or_default();
    for (camera, transform, projection, map, production) in &cameras {
        if !camera.is_active
            || !matches!(
                (view, map.is_some(), production.is_some()),
                (Workspace::Map, true, _) | (Workspace::Production, _, true)
            )
        {
            continue;
        }
        let pose = CameraPose::from_components(transform, projection);
        let Some(settled) = checkpoint.sample(pose, time.elapsed_secs_f64()) else {
            continue;
        };
        bevy::log::debug!(target: "session", campaign = %session.campaign.as_uuid(),
            viewed_period = session.viewed_tick, durable_period = session.durable_tick,
            perspective = session.context().perspective.label(), generation = session.generation,
            view = ?view, projection = pose.kind, lens = pose.lens, aspect_or_width = pose.aspect_or_width,
            position = ?pose.position.to_array(), rotation = ?pose.rotation.to_array(),
            settled, "observer camera checkpoint");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::{
        support, Launch, MapRail, NavigationPlugin, Place, PopoverKind, TitleMenu,
    };
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::observer_reader::{ObserverEconomySnapshot, ObserverVisibility};
    use babylon_persistence::production_observation::{ProductionSite, ProductionSnapshot};

    use crate::logging::RotatingSink;
    use crate::map_economy_lens::MaterialLensKind;
    use crate::production::ProductionReadingSection;
    use crate::ui::dossier_card::DossierFetchError;
    use bevy::ecs::schedule::SingleThreadedExecutor;
    use bevy::log::tracing_subscriber::fmt::Layer;
    use bevy::log::tracing_subscriber::layer::SubscriberExt as _;
    use std::time::Duration;
    use uuid::Uuid;

    const HIDDEN_SITE: &str = "undisclosed-production-id";
    const HIDDEN_LABEL: &str = "Undisclosed factory label";

    fn snapshot(session: &ObserverSession) -> ObserverEconomySnapshot {
        ObserverEconomySnapshot {
            campaign_id: session.campaign.as_uuid().to_string(),
            resolve_tick: session.viewed_tick,
            foundation_digest: "foundation".into(),
            nominal_world_hash: None,
            tick_content_hash: session.content_hash.clone(),
            envelope_digest: None,
            visibility: ObserverVisibility::FullObserver,
            counties: Vec::new(),
            production: Some(ProductionSnapshot {
                physical_routes: vec![],

                household_accounts: Vec::new(),
                household_service_accounts: Vec::new(),
                goods_price_accounts: Vec::new(),
                maintenance_account: None,
                content_authority_sha256: "a".repeat(64),
                road_source: None,
                physical_edges: Vec::new(),
                merchant_handling_accounts: Vec::new(),
                final_demand_accounts: Vec::new(),
                freight_capacity_accounts: Vec::new(),
                freight_order_definitions: Vec::new(),
                material_balance: None,
                labor_accounts: Vec::new(),
                staffing_accounts: Vec::new(),
                scenario_label: "Designed telemetry fixture".into(),
                duration: babylon_kernel::clock::CampaignDuration::Finite { final_period: 16 },
                sites: vec![ProductionSite {
                    function: "manufacturing".into(),
                    id: HIDDEN_SITE.into(),
                    name: HIDDEN_LABEL.into(),
                    location: "county:26163"
                        .parse()
                        .expect("the authored literal parses as the declared type"),
                    industry_code: Some("331".into()),
                    observed_employment: None,
                    inventory: Vec::new(),
                    roles: vec![
                        babylon_persistence::production_observation::ProductionSiteRole::Production,
                    ],
                    sector_code: Some("31-33".into()),
                    processes: vec![
                        babylon_persistence::production_observation::ProductionProcess {
                            id: "fixture-process".into(),
                            name: "Fixture process".into(),
                            output_good_id: "hidden-good-id".into(),
                            output_unit_id: "hidden-unit-id".into(),
                            output_good: "hidden-good-name".into(),
                            output_unit: "kg".into(),
                            output_per_batch: 1,
                            available_batches: 1,
                            planned_batches: None,
                            produced_batches: None,
                            inputs: Vec::new(),
                            labor: Vec::new(),
                        },
                    ],
                }],
                routes: Vec::new(),
                freight: Vec::new(),
                events: Vec::new(),
                observed_contexts: Vec::new(),
                national_observed_contexts: Vec::new(),
                process_attributions: Vec::new(),
                workplace_causes: Vec::new(),
                value_against_price: None,
                provenance: Vec::new(),
            }),
        }
    }

    fn captured(drive: impl FnOnce(&mut App)) -> String {
        captured_at(NavigationSnapshot::in_game(), drive)
    }

    /// Runs the telemetry systems with the app at `position`, and returns what they logged.
    fn captured_at(position: NavigationSnapshot, drive: impl FnOnce(&mut App)) -> String {
        let path =
            std::env::temp_dir().join(format!("babylon-observer-telemetry-{}", Uuid::new_v4()));
        let sink = RotatingSink::open(&path, 1024 * 1024, 2).expect("rotating sink");
        let subscriber = bevy::log::tracing_subscriber::registry()
            .with(Layer::default().with_ansi(false).with_writer(sink));
        let mut app = App::new();
        let mut session = ObserverSession::new(CampaignId::from_uuid(Uuid::nil()));
        session.foundation_digest = Some("foundation".into());
        session.ready(0, None);
        assert!(session.installed(&session.context()));
        app.insert_resource(ObserverFrame(Some(snapshot(&session)), None))
            .insert_resource(session)
            .init_resource::<ObserverUiState>()
            .init_resource::<ProductionNavigation>()
            .init_resource::<ObserverAudioSettings>()
            .init_resource::<UiScale>()
            .init_resource::<Time<Real>>()
            .init_resource::<SelectedCounty>()
            .init_resource::<ActiveCountyDossier>()
            .init_resource::<DossierPageView>()
            .init_resource::<DossierFetchState>()
            .configure_sets(
                Update,
                (
                    ObserverSet::Input,
                    ObserverSet::Receive,
                    ObserverSet::Install,
                    ObserverSet::Paint,
                )
                    .chain(),
            )
            .add_plugins(NavigationPlugin)
            .add_plugins(SessionLogPlugin);
        app.world_mut()
            .run_schedule(bevy::state::state::StateTransition);
        support::put_at(&mut app, position);
        app.edit_schedule(Startup, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
        app.edit_schedule(Update, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
        bevy::log::tracing::subscriber::with_default(subscriber, || {
            app.update();
            drive(&mut app);
            app.update();
        });
        let log = std::fs::read_to_string(path.join("babylon-client.log")).expect("captured log");
        std::fs::remove_dir_all(path).expect("remove exact owned test log");
        log
    }

    #[test]
    fn a_scoped_undisclosed_archive_response_does_not_log_the_requested_identity() {
        use crate::ui::dossier_card::{DossierRequestScope, InstalledDossier};
        use babylon_persistence::archive_revision::{
            ArchiveDossierRead, ArchiveDossierState, ArchiveDossierUnavailable, ArchiveReadScope,
        };
        use babylon_persistence::{ArchivePageRef, ArchiveSubjectKind};

        let log = captured(|app| {
            {
                let mut session = app.world_mut().resource_mut::<ObserverSession>();
                session.ready(1, Some("01".repeat(32)));
                let context = session.context();
                assert!(session.installed(&context));
            }
            let session = app.world().resource::<ObserverSession>();
            let campaign = session.campaign;
            let observer = session.context();
            let frame = snapshot(session);
            let atlas = CountyAtlas::parse(include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../assets/map/county_atlas.bin"
            )))
            .expect("the authored literal parses as the declared type");
            let wayne = atlas
                .index_of_fips("26163")
                .expect("the fixture call `index_of_fips` succeeds for the authored inputs");
            let scope = ArchiveReadScope::committed(campaign, 1, [1; 32])
                .expect("the fixture observation carries the committed value");
            let subject = ArchivePageRef::try_new(ArchiveSubjectKind::Place, "2674900".into())
                .expect("the authored fixture satisfies the constructor invariants");
            app.insert_resource(atlas)
                .insert_resource(SelectedCounty(Some(wayne)))
                .insert_resource(DossierCampaignId(campaign))
                .insert_resource(ObserverFrame(Some(frame), None))
                .init_resource::<DossierRefresh>()
                .insert_resource(ActiveCountyDossier(Some(InstalledDossier {
                    scope: DossierRequestScope {
                        campaign,
                        county_geoid: "26163".into(),
                        refresh_generation: 0,
                        observer: Some(observer),
                        read_scope: scope.clone(),
                        subject: subject.clone(),
                    },
                    read: ArchiveDossierRead {
                        scope,
                        subject,
                        durable_tick: 1,
                        processed_tick: 1,
                        state: ArchiveDossierState::Unavailable(
                            ArchiveDossierUnavailable::SubjectNotDisclosed,
                        ),
                    },
                })));
        });
        assert!(log.contains("status=\"unavailable\""), "{log}");
        assert!(log.contains("subject=\"none\""), "{log}");
        assert!(!log.contains("2674900"), "{log}");
    }

    #[test]
    fn requested_controls_and_acknowledged_state_use_distinct_records() {
        let log = captured(|app| {
            app.world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .write(ObserverCommand::Step);
            app.update();
            // The request alone cannot advance durability. The real session
            // state machine still requires a matching acknowledgement.
            assert_eq!(app.world().resource::<ObserverSession>().durable_tick, 0);
            let mut session = app.world_mut().resource_mut::<ObserverSession>();
            let request = session.begin_advance().expect("ready advance");
            assert!(session.acknowledge(request, 1, Some("committed".into())));
            session.archive_verified_tick = 1;
            session.playing = true;
            session.periods_per_second = 2.0;
            app.update();
            let mut ui = app.world_mut().resource_mut::<ObserverUiState>();
            ui.reduced_motion = true;
            ui.stop_on_delivery = true;
            ui.evidence_open = true;
            // One rail shows at a time, and a popover and the comparison cannot both be up,
            // so the log meets History, the readings and the comparison in turn.
            support::put_at(
                app,
                NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls)
                    .at(Place::Map(MapRail::History)),
            );
            app.update();
            app.world_mut()
                .resource_mut::<ProductionNavigation>()
                .reading_section = ProductionReadingSection::Freight;
            support::open_readings(app);
            app.update();
            support::put_at(
                app,
                NavigationSnapshot::title(TitleMenu::Comparison, Launch::Idle),
            );
            app.update();
            app.world_mut().resource_mut::<UiScale>().0 = 1.15;
            let mut audio = app.world_mut().resource_mut::<ObserverAudioSettings>();
            audio.track = 1;
            audio.music_volume = 0.5;
            audio.effects_volume = 0.0;
        });
        let requested = log
            .find("observer command requested")
            .expect("request record");
        let acknowledged = log
            .find("observer durable progress acknowledged")
            .expect("ack record");
        assert!(requested < acknowledged, "{log}");
        assert!(log.contains("command=\"step\""), "{log}");
        for field in [
            "durable_period=1",
            "archive_processed_period=1",
            "playing=true",
            "speed=2",
            "history=true",
            "reduced_motion=true",
            "comparison=true",
            "details=true",
            "reading_section=Freight",
            "disclosure=\"time\"",
            "evidence=true",
            "ui_scale=1.15",
            "track=1",
        ] {
            assert!(log.contains(field), "missing {field}: {log}");
        }
        assert!(
            log.contains("campaign=00000000-0000-0000-0000-000000000000"),
            "{log}"
        );
        assert!(log.contains("generation=2"), "{log}");
    }

    #[test]
    fn denied_clicks_log_each_revision_without_repeating_visible_feedback() {
        let log = captured(|app| {
            app.insert_resource(ObserverFeedback {
                message: Some("Wait for the current period to finish."),
                revision: 1,
                expires_at: 10.0,
            });
            app.update();
            for _ in 0..5 {
                app.update();
            }
            app.world_mut().resource_mut::<ObserverFeedback>().revision = 2;
            app.update();
            app.world_mut().resource_mut::<ObserverFeedback>().message = None;
            app.update();
        });
        assert_eq!(log.matches("observer command rejected").count(), 2, "{log}");
        assert_eq!(
            log.matches("Wait for the current period to finish.")
                .count(),
            2,
            "{log}"
        );
        assert!(
            !log.contains("observer durable progress acknowledged"),
            "{log}"
        );
    }

    #[test]
    fn preview_clears_logged_subjects_and_never_serializes_stale_requests_or_errors() {
        let log = captured(|app| {
            app.world_mut()
                .resource_mut::<ProductionNavigation>()
                .selected_site = Some(HIDDEN_SITE.into());
            app.update(); // Valid FullObserver selection can be identified.
            app.world_mut()
                .resource_mut::<ObserverSession>()
                .set_perspective(Perspective::PlayerKnowledge);
            app.world_mut().resource_mut::<ObserverUiState>().lens =
                crate::map_economy_lens::MapLens::Material {
                    kind: MaterialLensKind::ProducedThisPeriod,
                    good: Some(crate::map_economy_lens::MaterialGoodKey {
                        good_id: "hidden-good-id".into(),
                        unit_id: "hidden-unit-id".into(),
                    }),
                };
            let stale_context = ObservationContext {
                perspective: Perspective::FullObserver,
                ..app.world().resource::<ObserverSession>().context()
            };
            app.world_mut()
                .resource_mut::<Messages<ProductionCommand>>()
                .write(ProductionCommand::Select {
                    site_id: "never-disclose-this-request".into(),
                    context: stale_context,
                });
            // Both navigation and the old full-observer snapshot remain in
            // memory. The telemetry capability check must reject them itself.
            app.update();
            app.world_mut()
                .resource_mut::<ObserverSession>()
                .fail("postgres://user:secret@private".into());
            *app.world_mut().resource_mut::<DossierFetchState>() = DossierFetchState::Failed(
                DossierFetchError::ReadFailed("password=never-log-this".into()),
            );
        });
        assert!(log.contains(HIDDEN_SITE), "valid observer identity: {log}");
        let preview = log
            .split_once("perspective=\"PLAYER KNOWLEDGE\"")
            .expect("preview event")
            .1;
        assert!(
            !preview.contains(HIDDEN_SITE),
            "stale selected identity: {preview}"
        );
        assert!(
            preview.contains("selected_site=\"none_or_undisclosed\""),
            "clear event: {preview}"
        );
        for hidden in [
            HIDDEN_LABEL,
            "never-disclose-this-request",
            "password=",
            "postgres://",
            "hidden-good",
        ] {
            assert!(!log.contains(hidden), "sensitive {hidden}: {log}");
        }
        assert!(
            log.contains("command=\"production_select\""),
            "request without ID: {log}"
        );
        assert!(
            log.contains("status=\"read_failed\""),
            "bounded failure classification: {log}"
        );
    }

    #[test]
    fn idle_change_marks_do_not_repeat_applied_events() {
        let log = captured(|app| {
            for _ in 0..20 {
                app.world_mut()
                    .resource_mut::<ObserverSession>()
                    .set_changed();
                app.world_mut()
                    .resource_mut::<ObserverUiState>()
                    .set_changed();
                app.world_mut()
                    .resource_mut::<ProductionNavigation>()
                    .set_changed();
                app.world_mut()
                    .resource_mut::<ObserverAudioSettings>()
                    .set_changed();
                app.update();
            }
        });
        assert_eq!(log.matches("observer session applied").count(), 1, "{log}");
        assert_eq!(
            log.matches("observer presentation applied").count(),
            1,
            "{log}"
        );
        assert_eq!(log.matches("observer archive applied").count(), 1, "{log}");
        assert!(!log.contains("observer command requested"), "{log}");
    }

    /// What the log printed for the old mode fields at each position: the position, then
    /// `menu`, `splash`, `comparison` and `disclosure`. Written by hand from the table of the
    /// old fields (the warning and the introduction kept the menu and the splash up; the
    /// title closed the splash and kept the menu up; the comparison closed the menu and set
    /// its own flag; a game with no overlay had the menu down; a popover was the disclosure).
    fn printed_words() -> Vec<(NavigationSnapshot, bool, bool, bool, &'static str)> {
        let page = |page| NavigationSnapshot::title(page, Launch::Idle);
        vec![
            (NavigationSnapshot::warning(), true, true, false, "none"),
            (NavigationSnapshot::intro(), true, true, false, "none"),
            (page(TitleMenu::Home), true, false, false, "none"),
            (page(TitleMenu::SavedGames), true, false, false, "none"),
            (page(TitleMenu::Campaigns), true, false, false, "none"),
            (page(TitleMenu::Settings), true, false, false, "none"),
            (page(TitleMenu::Comparison), false, false, true, "none"),
            (NavigationSnapshot::launching(), true, false, false, "none"),
            (
                NavigationSnapshot::title(TitleMenu::SavedGames, Launch::Pending),
                true,
                false,
                false,
                "none",
            ),
            (
                NavigationSnapshot::title(TitleMenu::Campaigns, Launch::Pending),
                true,
                false,
                false,
                "none",
            ),
            (
                NavigationSnapshot::title(TitleMenu::Settings, Launch::Pending),
                true,
                false,
                false,
                "none",
            ),
            (
                NavigationSnapshot::title(TitleMenu::Comparison, Launch::Pending),
                false,
                false,
                true,
                "none",
            ),
            (NavigationSnapshot::in_game(), false, false, false, "none"),
            (
                NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
                false,
                false,
                false,
                "time",
            ),
            (
                NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker),
                false,
                false,
                false,
                "lens",
            ),
            (
                NavigationSnapshot::interface_tour(),
                false,
                false,
                false,
                "tour",
            ),
            (NavigationSnapshot::pause_menu(), true, false, false, "none"),
            (
                NavigationSnapshot::game_settings(),
                true,
                false,
                false,
                "none",
            ),
        ]
    }

    #[test]
    fn the_words_for_the_old_fields_match_the_table_at_every_position() {
        let table = printed_words();
        assert_eq!(
            table.len(),
            support::positions().len(),
            "the table covers every position"
        );
        for (position, menu, splash, comparison, disclosure) in table {
            assert_eq!(
                mode_words(position),
                ModeWords {
                    menu,
                    splash,
                    comparison,
                    disclosure
                },
                "the words at {position:?}"
            );
        }
    }

    #[test]
    fn the_log_prints_the_old_words_at_every_position() {
        for (position, menu, splash, comparison, disclosure) in printed_words() {
            let log = captured_at(position, |_| {});
            let line = log
                .lines()
                .rfind(|line| line.contains("observer presentation applied"))
                .unwrap_or_else(|| panic!("a presentation record at {position:?}: {log}"));
            for field in [
                format!("menu={menu}"),
                format!("splash={splash}"),
                format!("comparison={comparison}"),
                format!("disclosure=\"{disclosure}\""),
            ] {
                assert!(
                    line.contains(&field),
                    "{field} missing at {position:?}: {line}"
                );
            }
        }
    }

    #[test]
    fn the_log_prints_the_presentation_again_when_only_the_position_moves() {
        let log = captured_at(NavigationSnapshot::in_game(), |app| {
            support::put_at(app, NavigationSnapshot::pause_menu());
        });
        let lines: Vec<&str> = log
            .lines()
            .filter(|line| line.contains("observer presentation applied"))
            .collect();
        assert_eq!(
            lines.len(),
            2,
            "one record before the move and one after: {log}"
        );
        assert!(lines[0].contains("menu=false"), "{}", lines[0]);
        assert!(lines[1].contains("menu=true"), "{}", lines[1]);
    }

    #[test]
    fn the_camera_logs_only_where_the_world_is_live() {
        for position in support::positions() {
            let log = captured_at(position, |app| {
                let camera = app
                    .world_mut()
                    .spawn((
                        Camera::default(),
                        Transform::IDENTITY,
                        Projection::Perspective(PerspectiveProjection::default()),
                        ObserverMapCamera,
                    ))
                    .id();
                for step in 0_u16..30 {
                    app.world_mut()
                        .resource_mut::<Time<Real>>()
                        .advance_by(Duration::from_millis(10));
                    app.world_mut()
                        .get_mut::<Transform>(camera)
                        .expect("camera")
                        .translation
                        .x = f32::from(step);
                    app.update();
                }
            });
            assert_eq!(
                log.contains("observer camera checkpoint"),
                position.world_live(),
                "the camera record at {position:?}"
            );
        }
    }

    #[test]
    fn camera_logs_bounded_checkpoints_and_the_final_settled_pose() {
        let log = captured(|app| {
            let camera = app
                .world_mut()
                .spawn((
                    Camera::default(),
                    Transform::IDENTITY,
                    Projection::Perspective(PerspectiveProjection::default()),
                    ObserverMapCamera,
                ))
                .id();
            for position in 0_u16..100 {
                app.world_mut()
                    .resource_mut::<Time<Real>>()
                    .advance_by(Duration::from_millis(10));
                app.world_mut()
                    .get_mut::<Transform>(camera)
                    .expect("camera")
                    .translation
                    .x = f32::from(position);
                app.update();
            }
            for _ in 0..100 {
                app.world_mut()
                    .resource_mut::<Time<Real>>()
                    .advance_by(Duration::from_millis(10));
                app.update();
            }
        });
        assert_eq!(
            log.matches("observer camera checkpoint").count(),
            4,
            "{log}"
        );
        let last = log
            .lines()
            .rfind(|line| line.contains("observer camera checkpoint"))
            .expect("pose");
        assert!(
            last.contains("position=[99.0, 0.0, 0.0]") && last.contains("settled=true"),
            "{last}"
        );
    }
}
