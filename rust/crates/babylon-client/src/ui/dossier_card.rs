//! One canonical, scoped Archive observation composed into a native card.
//!
//! Async reads bind the exact installed period, commit identity, capability and
//! geographic selection. The same typed read feeds headless JSONL. Retained
//! publications stay explicitly pending until the reader verifies them; no
//! current-page search or global progress counter fills missing historical data.
//! Keyboard and pointer controls share admission and are checked again on apply.

use crate::visit_history::position::NavigationFocus;
use crate::visit_history::position::ReadingRegion;
use crate::visit_history::NavigationHistory;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::runtime_session::OrganizerView;
use babylon_persistence::{ArchivePageRef, ArchiveSubjectKind, SemanticArchiveReader};
use navigation::ArchiveNavigation;

use bevy::ecs::system::SystemParam;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task};

use crate::atlas::CountyAtlas;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::dossier;
use crate::map::SelectedCounty;
use crate::navigation::{Navigation, NavigationSnapshot};
use crate::observer::{ObservationContext, ObserverSession};
use crate::observer_focus::{
    FocusTree, ObserverFocusPolicy, ObserverFocusSystems, ObserverFocusTarget,
    ObserverKeyboardActivate,
};
use crate::observer_io::ObserverSet;
use crate::observer_layout::ObserverRegion;
use crate::observer_ui::ObserverCommand;
use crate::observer_ui::{ObserverFeedback, ObserverFontRole, ObserverFrame, ObserverUiState};
use crate::organizer::ui::OrganizerAction;
use crate::organizer::ui::{OrganizerArchiveRequested, OrganizerArchiveTarget};
use crate::organizer::OrganizerClient;
use crate::palette;
use crate::ui::dossier_compose;
use crate::ui::dossier_compose::{
    chronicle_header, DossierSegment, DossierTone, SignalDetailLevel, DOSSIER_DECISION_QUESTION,
    INVESTIGATE_SEALED_CHIP,
};
use crate::wiki::nav::{WikiPageRequested, WikiPageTarget};
use babylon_persistence::archive_revision::{
    ArchiveChangeCursor, ArchiveDossierBounds, ArchiveDossierLink, ArchiveDossierRead,
    ArchiveLinkedPageState, ArchiveReadScope,
};
use babylon_persistence::SemanticArchiveReaderError;
use bevy::tasks;
use bevy::text::LineBreak;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::time::Instant;
use uuid::Uuid;

/// `babylon-runtime`'s default campaign identity (`babylon-runtime.rs`), the
/// fallback when `BABYLON_CAMPAIGN_ID` is unset — the client reads the same
/// campaign the runtime writes by default.
const DEFAULT_CAMPAIGN_UUID: u128 = 0x2810_0000_0000_0000_0000_0000_0000_0001;
const CAMPAIGN_ENV: &str = "BABYLON_CAMPAIGN_ID";

use super::dossier_navigation as navigation;

#[cfg(test)]
#[path = "dossier_navigation_tests.rs"]
mod navigation_tests;

/// The canonical campaign identity the dossier card reads under:
/// `BABYLON_CAMPAIGN_ID` when it is a canonical UUID, else the runtime's
/// pinned default campaign.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DossierCampaignId(pub CampaignId);

impl Default for DossierCampaignId {
    fn default() -> Self {
        let from_env = std::env::var(CAMPAIGN_ENV).ok().and_then(|raw| {
            if let Ok(uuid) = Uuid::parse_str(&raw) {
                Some(uuid)
            } else {
                log::warn!("{CAMPAIGN_ENV} is not a canonical UUID; using the default campaign");
                None
            }
        });
        Self(CampaignId::from_uuid(
            from_env.unwrap_or_else(|| Uuid::from_u128(DEFAULT_CAMPAIGN_UUID)),
        ))
    }
}

/// Exact request identity retained beside the single canonical Archive read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DossierRequestScope {
    pub campaign: CampaignId,
    pub county_geoid: String,
    pub refresh_generation: u64,
    pub observer: Option<ObservationContext>,
    pub read_scope: ArchiveReadScope,
    pub subject: ArchivePageRef,
}

/// A retained, disclosed link, captured at the page that offered it.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct SubjectPageRequest {
    pub scope: DossierRequestScope,
    pub kind: String,
    pub id: String,
    pub label: Option<String>,
}

/// Geographic selection remains independent of the inspected Archive subject.
#[derive(Resource, Clone, Debug, PartialEq, Eq, Default)]
pub enum DossierPageView {
    #[default]
    Card,
    Subject(Box<SubjectPageRequest>),
}

/// Request identity and its one canonical response; no duplicate page projection.
#[derive(Clone, Debug, PartialEq)]
pub struct InstalledDossier {
    pub scope: DossierRequestScope,
    pub read: ArchiveDossierRead,
}

/// The installed observation. Consumers must admit its captured scope before reading.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct ActiveCountyDossier(pub Option<InstalledDossier>);

impl ActiveCountyDossier {
    /// Admit one exact observed period, capability, selection and refresh generation.
    #[must_use]
    pub fn for_observer(
        &self,
        session: &ObserverSession,
        frame: &ObserverFrame,
        refresh_generation: u64,
        selected_county_geoid: &str,
    ) -> Option<&ArchiveDossierRead> {
        self.0
            .as_ref()?
            .for_observer(session, frame, refresh_generation, selected_county_geoid)
    }
}

impl InstalledDossier {
    fn for_observer(
        &self,
        session: &ObserverSession,
        frame: &ObserverFrame,
        refresh_generation: u64,
        selected_county_geoid: &str,
    ) -> Option<&ArchiveDossierRead> {
        let installed = self;
        let snapshot = frame.for_session(session)?;
        let read_scope = dossier::observation_scope(
            session.campaign,
            snapshot.resolve_tick,
            snapshot.tick_content_hash.as_deref(),
        )
        .ok()?;
        (installed.scope.campaign == session.campaign
            && installed.scope.county_geoid == selected_county_geoid
            && installed.scope.refresh_generation == refresh_generation
            && installed
                .scope
                .observer
                .as_ref()
                .is_some_and(|scope| session.accepts(scope))
            && installed.scope.read_scope == read_scope
            && installed.read.scope == read_scope
            && installed.read.subject == installed.scope.subject)
            .then_some(&installed.read)
    }
}

/// Acknowledged runtime/Archive progress refreshes a held selection.
#[derive(Resource, Debug, Default)]
pub struct DossierRefresh(pub u64);
impl DossierRefresh {
    /// Advances the held-selection refresh generation.
    ///
    /// # Panics
    /// Panics if the refresh generation exhausts `u64`.
    pub fn bump(&mut self) {
        self.0 = self
            .0
            .checked_add(1)
            .expect("dossier refresh generation exhausted");
    }
}

/// Why one dossier read failed; database errors never become content absence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DossierFetchError {
    ReaderAbsent(String),
    ReadFailed(String),
}
impl std::fmt::Display for DossierFetchError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::ReaderAbsent(detail) => {
                write!(formatter, "Archive reader not configured ({detail})")
            }
            Self::ReadFailed(detail) => write!(formatter, "Archive fetch failed — {detail}"),
        }
    }
}

/// One read task, explicit waiting, or a read failure.
#[derive(Resource, Debug, Default)]
pub enum DossierFetchState {
    #[default]
    Idle,
    WaitingForObservation,
    InFlight {
        scope: DossierRequestScope,
        task: Task<Result<InstalledDossier, DossierFetchError>>,
    },
    Failed(DossierFetchError),
}

#[derive(Resource, Default, Debug, PartialEq, Eq)]
pub(super) struct DossierPresentation {
    pub(super) cursor: Option<ArchiveChangeCursor>,
    pub(super) details_open: bool,
    pub(super) technical_open: bool,
}

impl DossierPresentation {
    fn signal_detail(&self) -> SignalDetailLevel {
        if self.details_open && self.technical_open {
            SignalDetailLevel::Technical
        } else if self.details_open {
            SignalDetailLevel::Expanded
        } else {
            SignalDetailLevel::Collapsed
        }
    }
}

/// The decision that opened this reading remains reachable while navigating its pages.
#[derive(Resource, Default)]
struct OrganizerArchiveOrigin(Option<CampaignId>);

#[derive(Component)]
struct OrganizerArchiveReturn;

#[derive(Component)]
struct DossierSection(DossierZone);

fn fetch_dossier(
    scope: DossierRequestScope,
    cursor: Option<ArchiveChangeCursor>,
) -> Result<InstalledDossier, DossierFetchError> {
    let read_error =
        |error: SemanticArchiveReaderError| DossierFetchError::ReadFailed(error.to_string());
    let reader = SemanticArchiveReader::from_env()
        .map_err(|error| DossierFetchError::ReaderAbsent(error.to_string()))?;
    let bounds = ArchiveDossierBounds::try_new(32, cursor)
        .map_err(|error| DossierFetchError::ReadFailed(error.to_string()))?;
    let read = reader
        .dossier_as_of(&scope.read_scope, &scope.subject, &bounds)
        .map_err(read_error)?;
    if read.scope != scope.read_scope || read.subject != scope.subject {
        return Err(DossierFetchError::ReadFailed(
            "Archive returned a different observation".into(),
        ));
    }
    Ok(InstalledDossier { scope, read })
}

// ---- Card chrome ----

/// Which zone of the card one entity renders. One marker per zone so the
/// repaint finds its targets and headless tests can assert the whole zone
/// tree exists and renders the expected text (the same pub-marker pattern
/// the observer text surfaces use).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum DossierZone {
    /// The county title line.
    Title,
    /// The ADR249 decision question, one per display.
    Question,
    /// The durable/verified dual-tick honesty header (R9).
    DualTick,
    /// The signal atom rows.
    Signals,
    /// The place-link chips.
    Places,
    /// The supersession feed.
    Chronicle,
    /// The actions footer (the sealed Investigate chip).
    Actions,
}

/// The card root marker.
#[derive(Component, Debug)]
pub struct DossierCardRoot;

/// A place-link chip entity; also carries the base border color so the
/// hover-out observer can restore it without re-deriving chip state.
#[derive(Component, Clone, Debug)]
struct PlaceChipNode {
    control: DossierControl,
    base_border: Color,
}

/// The dossier's way-in to the wiki page of its subject, a county or the
/// subject of a subject page: one request carrying the exact subject
/// identity. Opening the wiki never mutates dossier view state, so it is its
/// own message, not a dossier control.
#[derive(Component, Clone, Debug)]
struct WikiWayInNode {
    request: WikiPageRequested,
}

/// The border of the way-in while the pointer is off it.
const WAY_IN_BORDER: Color = palette::DIM;

const CARD_SURFACE: SurfaceId = SurfaceId::CountyDossier;

pub(crate) fn tone_color(tone: DossierTone) -> Color {
    match tone {
        DossierTone::Bone => palette::BONE,
        DossierTone::BoneDim => palette::BONE.with_alpha(0.7),
        DossierTone::Gold => palette::GOLD,
        DossierTone::Crimson => palette::CRIMSON,
        DossierTone::Dim => palette::DIM,
    }
}

fn section_header(text: &str) -> impl Bundle {
    (
        Text::new(text),
        TextColor(palette::GOLD),
        TextFont {
            font_size: FontSize::Px(11.0),
            ..default()
        },
        ObserverFontRole::Body,
        DeclaredSurface::new(CARD_SURFACE),
    )
}

fn gold_rule() -> impl Bundle {
    (
        Node {
            width: percent(100),
            height: px(1),
            ..default()
        },
        BackgroundColor(palette::GOLD.with_alpha(0.25)),
    )
}

/// `Startup` system: spawns the right-docked dossier card chrome — the
/// client's first styled card (FIELD panel, gold hairline border, soft
/// shadow, gold rules between zones), with every zone present but empty;
/// the repaint fills zones from resources.
fn spawn_dossier_card(mut commands: Commands) {
    let zone = |kind: DossierZone| (kind, DeclaredSurface::new(CARD_SURFACE));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(24),
                top: px(24),
                bottom: px(24),
                width: px(384),
                flex_direction: FlexDirection::Column,
                row_gap: px(12),
                padding: UiRect::all(px(16)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(6)),
                ..default()
            },
            BackgroundColor(palette::FIELD.with_alpha(0.93)),
            BorderColor::all(palette::GOLD.with_alpha(0.35)),
            BoxShadow::new(Color::BLACK.with_alpha(0.5), px(0), px(4), px(0), px(8)),
            ZIndex(5),
            Visibility::Hidden,
            DeclaredSurface::new(CARD_SURFACE),
            DossierCardRoot,
            ReadingRegion::Archive,
            TabGroup::new(20),
        ))
        .with_children(|card| {
            spawn_organizer_return(card);
            card.spawn((
                Text::new(""),
                TextColor(palette::BONE),
                TextFont {
                    font_size: FontSize::Px(24.0),
                    ..default()
                },
                ObserverFontRole::Display,
                zone(DossierZone::Title),
                NavigationFocus::Reading(ReadingRegion::Archive),
                ObserverFocusTarget::reading(None),
            ));
            card.spawn((
                Text::new(""),
                TextColor(palette::GOLD),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                ObserverFontRole::Body,
                zone(DossierZone::Question),
            ));
            card.spawn((
                Text::new(""),
                TextFont::default(),
                ObserverFontRole::Body,
                zone(DossierZone::DualTick),
            ));
            card.spawn(gold_rule());
            card.spawn(section_header("S I G N A L S"));
            card.spawn((
                Text::new(""),
                TextFont::default(),
                ObserverFontRole::Exact,
                zone(DossierZone::Signals),
            ));
            spawn_optional_sections(card);
            card.spawn(gold_rule());
            spawn_sealed_actions(card);
        });
}

fn spawn_optional_sections(card: &mut ChildSpawnerCommands) {
    let zone = |kind: DossierZone| (kind, DeclaredSurface::new(CARD_SURFACE));
    for kind in [DossierZone::Places, DossierZone::Chronicle] {
        card.spawn((
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Column,
                row_gap: px(12),
                flex_shrink: 0.0,
                ..default()
            },
            DossierSection(kind),
        ))
        .with_children(|section| {
            section.spawn(gold_rule());
            if kind == DossierZone::Places {
                section.spawn(section_header("P L A C E S"));
                section.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: px(6),
                        row_gap: px(6),
                        ..default()
                    },
                    zone(kind),
                ));
            } else {
                section.spawn(section_header("C H R O N I C L E"));
                section.spawn((
                    Text::new(""),
                    TextFont::default(),
                    ObserverFontRole::Exact,
                    zone(kind),
                ));
            }
        });
    }
}

fn spawn_organizer_return(card: &mut ChildSpawnerCommands) {
    card.spawn((
        Node {
            display: Display::None,
            flex_shrink: 0.0,
            ..default()
        },
        OrganizerArchiveReturn,
    ))
    .with_children(|navigation| {
        crate::organizer::ui::button(navigation, "Back to this decision", OrganizerAction::Open);
    });
}

fn spawn_sealed_actions(card: &mut ChildSpawnerCommands) {
    // Actions footer: the visibly-unavailable Investigate chip.
    card.spawn((
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            row_gap: px(8),
            padding: UiRect::axes(px(8), px(4)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(4)),
            ..default()
        },
        BorderColor::all(palette::DIM),
        DossierZone::Actions,
        DeclaredSurface::new(CARD_SURFACE),
    ))
    .with_child((
        Text::new(INVESTIGATE_SEALED_CHIP),
        TextColor(palette::DIM),
        TextFont {
            font_size: FontSize::Px(11.0),
            ..default()
        },
        ObserverFontRole::Body,
        DeclaredSurface::new(CARD_SURFACE),
    ));
}

#[derive(SystemParam)]
pub(super) struct DossierReadIdentity<'w> {
    pub(super) campaign: Res<'w, DossierCampaignId>,
    pub(super) refresh: Res<'w, DossierRefresh>,
    pub(super) selected: Res<'w, SelectedCounty>,
    pub(super) atlas: Option<Res<'w, CountyAtlas>>,
    pub(super) observer: Option<Res<'w, ObserverSession>>,
    pub(super) organizer: Option<Res<'w, OrganizerClient>>,
    pub(super) frame: Option<Res<'w, ObserverFrame>>,
}

fn disclosed_organization(view: &OrganizerView, actor_id: u64) -> Option<&str> {
    if actor_id == view.actor_id {
        Some(&view.organization_label)
    } else if actor_id == view.workplace_partner_id {
        Some(&view.workplace_partner_label)
    } else if actor_id == view.neighborhood_partner_id {
        Some(&view.neighborhood_partner_label)
    } else {
        view.aid_partners
            .iter()
            .find(|p| p.actor_id == actor_id)
            .map(|p| p.label.as_str())
    }
}

impl DossierReadIdentity<'_> {
    pub(super) fn organizer_subject(&self, page: &DossierPageView) -> bool {
        let DossierPageView::Subject(request) = page else {
            return false;
        };
        let Some(session) = &self.observer else {
            return false;
        };
        let Some(view) = self
            .organizer
            .as_ref()
            .and_then(|client| client.view.as_ref())
        else {
            return false;
        };
        session.organizer_enabled
            && request.scope.campaign == session.campaign
            && match request.kind.as_str() {
                "workplace" => request.id == view.workplace_id.to_string(),
                "organization" => request
                    .id
                    .parse()
                    .ok()
                    .and_then(|id| disclosed_organization(view, id))
                    .is_some(),
                _ => false,
            }
    }

    fn county(&self) -> Option<&str> {
        self.atlas
            .as_ref()?
            .county(self.selected.0?)
            .map(|county| county.fips)
    }

    pub(super) fn scope(&self, view: &DossierPageView) -> Option<DossierRequestScope> {
        let county = self.county()?;
        let session = self.observer.as_ref()?;
        let snapshot = self.frame.as_ref()?.for_session(session)?;
        if session.campaign != self.campaign.0 {
            return None;
        }
        let observer = Some(session.context());
        let read_scope = dossier::observation_scope(
            session.campaign,
            snapshot.resolve_tick,
            snapshot.tick_content_hash.as_deref(),
        )
        .ok()?;
        let subject = match view {
            DossierPageView::Card => {
                ArchivePageRef::try_new(ArchiveSubjectKind::County, county.into()).ok()?
            }
            DossierPageView::Subject(request) => request.target()?,
        };
        Some(DossierRequestScope {
            campaign: self.campaign.0,
            county_geoid: county.into(),
            refresh_generation: self.refresh.0,
            observer,
            read_scope,
            subject,
        })
    }

    pub(super) fn admits(&self, installed: &InstalledDossier, view: &DossierPageView) -> bool {
        let Some(expected) = self.scope(view) else {
            return false;
        };
        if expected.campaign != installed.scope.campaign
            || expected.county_geoid != installed.scope.county_geoid
            || expected.refresh_generation != installed.scope.refresh_generation
            || expected.observer != installed.scope.observer
            || expected.subject != installed.scope.subject
            || installed.read.scope != installed.scope.read_scope
            || installed.read.subject != installed.scope.subject
        {
            return false;
        }
        match (&self.observer, &self.frame) {
            (Some(session), Some(frame)) => installed
                .for_observer(session, frame, self.refresh.0, &expected.county_geoid)
                .is_some(),
            _ => false,
        }
    }
}

impl SubjectPageRequest {
    pub(super) fn target(&self) -> Option<ArchivePageRef> {
        let kind = match self.kind.as_str() {
            "county" => ArchiveSubjectKind::County,
            "place" => ArchiveSubjectKind::Place,
            "workplace" => ArchiveSubjectKind::Workplace,
            "organization" => ArchiveSubjectKind::Organization,
            _ => return None,
        };
        ArchivePageRef::try_new(kind, self.id.clone()).ok()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FetchKey {
    scope: DossierRequestScope,
    cursor: Option<ArchiveChangeCursor>,
}

fn same_navigation_scope(left: &DossierRequestScope, right: &DossierRequestScope) -> bool {
    left.campaign == right.campaign
        && left.county_geoid == right.county_geoid
        && left.observer == right.observer
        && left.read_scope == right.read_scope
}

fn drive_dossier_fetch(
    identity: DossierReadIdentity,
    mut last: Local<Option<FetchKey>>,
    mut state: ResMut<DossierFetchState>,
    mut projection: ResMut<ActiveCountyDossier>,
    mut view: ResMut<DossierPageView>,
    mut presentation: ResMut<DossierPresentation>,
) {
    let missing_read = matches!(*state, DossierFetchState::Idle) && projection.0.is_none();
    if last.is_some()
        && !missing_read
        && !identity.campaign.is_changed()
        && !identity.refresh.is_changed()
        && !identity.selected.is_changed()
        && !view.is_changed()
        && !presentation.is_changed()
        && !identity
            .observer
            .as_ref()
            .is_some_and(DetectChanges::is_changed)
        && !identity
            .frame
            .as_ref()
            .is_some_and(DetectChanges::is_changed)
    {
        return;
    }
    let Some(mut scope) = identity.scope(&view) else {
        if last.take().is_some() || projection.0.is_some() {
            projection.0 = None;
            if !identity.organizer_subject(&view) {
                *view = DossierPageView::Card;
            }
            *presentation = DossierPresentation::default();
        }
        let next = if identity.selected.0.is_some() {
            DossierFetchState::WaitingForObservation
        } else {
            DossierFetchState::Idle
        };
        if !matches!(
            (&*state, &next),
            (DossierFetchState::Idle, DossierFetchState::Idle)
                | (
                    DossierFetchState::WaitingForObservation,
                    DossierFetchState::WaitingForObservation
                )
        ) {
            *state = next;
        }
        return;
    };
    if last
        .as_ref()
        .is_some_and(|old| !same_navigation_scope(&old.scope, &scope))
        && !identity.organizer_subject(&view)
    {
        *view = DossierPageView::Card;
        *presentation = DossierPresentation::default();
        scope = identity
            .scope(&view)
            .expect("the selected county scope was admitted");
    }
    let key = FetchKey {
        scope: scope.clone(),
        cursor: presentation.cursor.clone(),
    };
    if last.as_ref() == Some(&key) && !missing_read {
        return;
    }
    *last = Some(key);
    projection.0 = None;
    let cursor = presentation.cursor.clone();
    let request = scope.clone();
    let task = AsyncComputeTaskPool::get().spawn(async move {
        let started = Instant::now();
        let campaign = request.campaign;
        let tick = request.read_scope.tick();
        let generation = request.refresh_generation;
        let perspective = request.observer.as_ref().map(|context| context.perspective);
        let result = fetch_dossier(request, cursor);
        bevy::log::info!(target: "babylon_client::timing",
            stage = "authenticated_archive_card_read",
            campaign = %campaign.as_uuid(),
            tick,
            generation,
            perspective = ?perspective,
            elapsed_us = started.elapsed().as_micros(),
            success = result.is_ok(),
            "Archive card read completed");
        result
    });
    *state = DossierFetchState::InFlight { scope, task };
}

fn collect_dossier_fetch(
    mut state: ResMut<DossierFetchState>,
    mut projection: ResMut<ActiveCountyDossier>,
    identity: DossierReadIdentity,
    view: Res<DossierPageView>,
) {
    let DossierFetchState::InFlight { scope, .. } = &*state else {
        return;
    };
    if identity.scope(&view).as_ref() != Some(scope) {
        *state = DossierFetchState::Idle;
        projection.0 = None;
        return;
    }
    let expected = scope.clone();
    let DossierFetchState::InFlight { task, .. } = state.bypass_change_detection() else {
        unreachable!()
    };
    let Some(result) = tasks::block_on(bevy::tasks::futures_lite::future::poll_once(task)) else {
        return;
    };
    *state = match result {
        Ok(installed) if identity.admits(&installed, &view) && installed.scope == expected => {
            projection.0 = Some(installed);
            DossierFetchState::Idle
        }
        Ok(_) => DossierFetchState::Failed(DossierFetchError::ReadFailed(
            "Archive returned a different observation than requested".into(),
        )),
        Err(error) => DossierFetchState::Failed(error),
    };
}

/// Rebuilds one zone entity's content from toned segments: despawn the old
/// children, spawn one `TextSpan` per segment (the client's first span
/// children — per-span color and size).
fn set_segments(commands: &mut Commands, zone: Entity, segments: &[DossierSegment]) {
    commands.entity(zone).despawn_related::<Children>();
    for segment in segments {
        commands.entity(zone).with_child((
            TextSpan::new(segment.text.clone()),
            TextColor(tone_color(segment.tone)),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            ObserverFontRole::Body,
            DeclaredSurface::new(CARD_SURFACE),
        ));
    }
}

/// Rebuilds one zone entity as a single styled line.
fn set_line(
    commands: &mut Commands,
    zone: Entity,
    text: String,
    color: Color,
    font_size: f32,
    font_role: ObserverFontRole,
) {
    commands.entity(zone).despawn_related::<Children>();
    commands.entity(zone).with_child((
        TextSpan::new(text),
        TextColor(color),
        TextFont {
            font_size: FontSize::Px(font_size),
            ..default()
        },
        font_role,
        DeclaredSurface::new(CARD_SURFACE),
    ));
}

/// Rebuilds one zone entity's children as one multi-segment row per entry
/// (signal rows, chronicle rows) — each row a `Text` with `TextSpan`
/// children.
fn set_segment_rows(commands: &mut Commands, zone: Entity, rows: &[Vec<DossierSegment>]) {
    commands.entity(zone).despawn_related::<Children>().insert((
        Node {
            width: percent(100),
            min_width: px(0),
            max_width: percent(100),
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            row_gap: px(12),
            ..default()
        },
        TextLayout::linebreak(LineBreak::WordOrCharacter),
    ));
    for row in rows {
        commands.entity(zone).with_children(|parent| {
            parent
                .spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextLayout::linebreak(LineBreak::WordOrCharacter),
                    Node {
                        width: percent(100),
                        min_width: px(0),
                        max_width: percent(100),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    ObserverFontRole::Exact,
                    DeclaredSurface::new(CARD_SURFACE),
                ))
                .with_children(|text| {
                    for segment in row {
                        text.spawn((
                            TextSpan::new(segment.text.clone()),
                            TextColor(tone_color(segment.tone)),
                            TextFont {
                                font_size: FontSize::Px(if segment.tone == DossierTone::Dim {
                                    11.0
                                } else {
                                    14.0
                                }),
                                ..default()
                            },
                            ObserverFontRole::Exact,
                            DeclaredSurface::new(CARD_SURFACE),
                        ));
                    }
                });
        });
    }
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub(super) enum DossierControl {
    Link(SubjectPageRequest),
    Back(DossierRequestScope),
    More(DossierRequestScope, ArchiveChangeCursor),
    First(DossierRequestScope),
    Details(DossierRequestScope),
    Technical(DossierRequestScope),
    OpenDetails(DossierRequestScope, u64),
}
impl DossierControl {
    fn scope(&self) -> &DossierRequestScope {
        match self {
            Self::Link(request) => &request.scope,
            Self::Back(scope)
            | Self::More(scope, _)
            | Self::First(scope)
            | Self::Technical(scope)
            | Self::Details(scope)
            | Self::OpenDetails(scope, _) => scope,
        }
    }
}

pub(super) fn chip_request(
    link: &ArchiveDossierLink,
    scope: &DossierRequestScope,
) -> SubjectPageRequest {
    SubjectPageRequest {
        scope: scope.clone(),
        kind: link.target.kind().as_str().into(),
        id: link.target.id().into(),
        label: link.retained_label.clone(),
    }
}

pub(super) fn navigable_link(link: &ArchiveDossierLink) -> bool {
    matches!(
        link.target_state,
        ArchiveLinkedPageState::KnownReady | ArchiveLinkedPageState::KnownPending
    )
}

fn set_chips(
    commands: &mut Commands,
    zone: Entity,
    links: &[ArchiveDossierLink],
    scope: &DossierRequestScope,
) {
    commands.entity(zone).despawn_related::<Children>();
    for link in links {
        let label = if link.target_state == ArchiveLinkedPageState::Unknown {
            babylon_persistence::fog_chip(link.target.kind().as_str(), link.target.id())
        } else {
            link.retained_label.clone().unwrap_or_else(|| {
                format!("{} · {}", link.target.kind().as_str(), link.target.id())
            })
        };
        let text = match link.target_state {
            ArchiveLinkedPageState::KnownReady | ArchiveLinkedPageState::Unknown => label,
            state => format!("{label} · {}", crate::dossier::link_state_label(state)),
        };
        spawn_control(
            commands,
            zone,
            text,
            DossierControl::Link(chip_request(link, scope)),
        );
    }
}

/// Focused activation of the wiki way-in opens its page (ADR352).
fn wiki_way_in_activate(
    event: On<ObserverKeyboardActivate>,
    nodes: Query<&WikiWayInNode>,
    mut writer: MessageWriter<WikiPageRequested>,
) {
    let Ok(node) = nodes.get(event.entity) else {
        return;
    };
    writer.write(node.request.clone());
}

/// A pointer click on the wiki way-in opens the same page as its keyboard
/// activation. A way-in that is not admitted now opens nothing, as its own
/// keyboard activation refuses.
fn on_wiki_way_in_click(
    click: On<PointerClick>,
    nodes: Query<(&WikiWayInNode, &ObserverFocusTarget)>,
    mut writer: MessageWriter<WikiPageRequested>,
) {
    if let Ok((node, target)) = nodes.get(click.entity) {
        if target.available {
            writer.write(node.request.clone());
        }
    }
}

fn on_wiki_way_in_over(
    over: On<PointerOver>,
    mut nodes: Query<&mut BorderColor, With<WikiWayInNode>>,
) {
    if let Ok(mut border) = nodes.get_mut(over.entity) {
        *border = BorderColor::all(palette::GOLD);
    }
}

fn on_wiki_way_in_out(
    out: On<PointerOut>,
    mut nodes: Query<&mut BorderColor, With<WikiWayInNode>>,
) {
    if let Ok(mut border) = nodes.get_mut(out.entity) {
        *border = BorderColor::all(WAY_IN_BORDER);
    }
}

fn spawn_control(commands: &mut Commands, zone: Entity, label: String, control: DossierControl) {
    let focus_key = navigation::focus_key(&control);
    commands.entity(zone).with_children(|parent| {
        let entity = parent
            .spawn((
                Node {
                    padding: UiRect::axes(px(8), px(4)),
                    border: UiRect::bottom(px(1)),
                    ..default()
                },
                BackgroundColor(palette::MUTED_DARK.with_alpha(0.85)),
                BorderColor::all(palette::DIM),
                ObserverFocusTarget::action(control.scope().observer.clone()),
                PlaceChipNode {
                    control,
                    base_border: palette::DIM,
                },
                DeclaredSurface::new(CARD_SURFACE),
            ))
            .observe(on_place_chip_click)
            .observe(on_place_chip_over)
            .observe(on_place_chip_out)
            .with_child((
                Text::new(label),
                TextColor(palette::BONE),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                ObserverFontRole::Body,
                DeclaredSurface::new(CARD_SURFACE),
            ))
            .id();
        if let Some(key) = focus_key {
            parent
                .commands()
                .entity(entity)
                .insert(NavigationFocus::Archive(key));
        }
    });
}

#[derive(SystemParam)]
struct DossierReadContext<'w> {
    identity: DossierReadIdentity<'w>,
    projection: Res<'w, ActiveCountyDossier>,
    fetch: Res<'w, DossierFetchState>,
    ui: Option<Res<'w, ObserverUiState>>,
    position: Navigation<'w>,
}
impl DossierReadContext<'_> {
    fn visible(&self) -> bool {
        self.identity.selected.0.is_some()
            && self.position.world_live()
            && self.position.shows_dossier()
    }
    fn admits(&self, control: &DossierControl, view: &DossierPageView) -> bool {
        admitted_control(
            control,
            &self.identity,
            &self.projection,
            &self.fetch,
            self.position.snapshot(),
            view,
        )
    }
}

fn admitted_control(
    control: &DossierControl,
    identity: &DossierReadIdentity,
    projection: &ActiveCountyDossier,
    fetch: &DossierFetchState,
    position: NavigationSnapshot,
    view: &DossierPageView,
) -> bool {
    if identity.selected.0.is_none() || !position.world_live() || !position.shows_dossier() {
        return false;
    }
    if let DossierControl::Back(scope) = control {
        return matches!(view, DossierPageView::Subject(_))
            && identity.scope(view).as_ref() == Some(scope);
    }
    if !matches!(fetch, DossierFetchState::Idle) {
        return false;
    }
    let Some(installed) = projection
        .0
        .as_ref()
        .filter(|installed| identity.admits(installed, view))
    else {
        return false;
    };
    if control.scope() != &installed.scope {
        return false;
    }
    let page = dossier::retained_page(&installed.read);
    match control {
        DossierControl::Link(request) => page.is_some_and(|page| {
            page.links.iter().any(|link| {
                navigable_link(link) && chip_request(link, &installed.scope) == *request
            })
        }),
        DossierControl::Back(_) => matches!(view, DossierPageView::Subject(_)),
        DossierControl::More(_, cursor) => {
            page.is_some_and(|page| page.changes.next_cursor.as_ref() == Some(cursor))
        }
        DossierControl::First(_)
        | DossierControl::Details(_)
        | DossierControl::Technical(_)
        | DossierControl::OpenDetails(_, _) => page.is_some(),
    }
}

#[derive(SystemParam)]
pub(super) struct DossierRefusal<'w> {
    pub(super) feedback: Option<ResMut<'w, ObserverFeedback>>,
    pub(super) time: Option<Res<'w, Time>>,
}
impl DossierRefusal<'_> {
    fn reject(&mut self) {
        if let Some(feedback) = &mut self.feedback {
            feedback.reject(
                "This Archive control belongs to an unavailable observation.",
                self.time
                    .as_ref()
                    .map_or(0.0, |time| time.elapsed_secs_f64()),
            );
        }
    }
}

fn dispatch_control(
    control: &DossierControl,
    context: &DossierReadContext,
    view: &DossierPageView,
    refusal: &mut DossierRefusal,
    requests: &mut MessageWriter<DossierControl>,
    subjects: &mut MessageWriter<SubjectPageRequest>,
) -> bool {
    if context.admits(control, view) {
        requests.write(control.clone());
        if let DossierControl::Link(request) = control {
            subjects.write(request.clone());
        }
        true
    } else {
        refusal.reject();
        false
    }
}

/// A private qualification request for the existing evidence control.
#[derive(Message)]
pub(crate) struct OpenArchiveEvidence(pub u64);

#[derive(EntityEvent)]
struct PrivateEvidenceActivate {
    #[event_target]
    entity: Entity,
    scope: DossierRequestScope,
    sequence: u64,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ArchiveEvidenceApplied;

#[derive(Resource, Default)]
pub(crate) struct ArchiveEvidenceReceipt(Option<(u64, EvidenceRouteResult)>);

enum EvidenceRouteResult {
    Pending(DossierRequestScope),
    Finished(Result<(), &'static str>),
}

impl ArchiveEvidenceReceipt {
    fn pending(&self, sequence: u64, scope: &DossierRequestScope) -> bool {
        matches!(&self.0, Some((received, EvidenceRouteResult::Pending(current)))
            if *received == sequence && current == scope)
    }

    fn finish(
        &mut self,
        sequence: u64,
        scope: &DossierRequestScope,
        result: Result<(), &'static str>,
    ) {
        if self.pending(sequence, scope) {
            self.0 = Some((sequence, EvidenceRouteResult::Finished(result)));
        }
    }

    pub(crate) fn result(&self, sequence: u64) -> Option<Result<(), &'static str>> {
        match self.0.as_ref() {
            Some((received, EvidenceRouteResult::Finished(result))) if *received == sequence => {
                Some(*result)
            }
            _ => None,
        }
    }
}

#[derive(SystemParam)]
struct EvidenceSelection<'w, 's> {
    context: DossierReadContext<'w>,
    view: Res<'w, DossierPageView>,
    presentation: Res<'w, DossierPresentation>,
    tree: FocusTree<'w, 's>,
    policy: Res<'w, ObserverFocusPolicy>,
    chips: Query<
        'w,
        's,
        (
            Entity,
            &'static PlaceChipNode,
            Option<&'static CalculatedClip>,
        ),
    >,
}

fn open_archive_evidence(
    mut requests: MessageReader<OpenArchiveEvidence>,
    selection: EvidenceSelection,
    mut receipt: ResMut<ArchiveEvidenceReceipt>,
    mut commands: Commands,
) {
    let EvidenceSelection {
        context,
        view,
        presentation,
        tree,
        policy,
        chips,
    } = selection;
    for request in requests.read() {
        let mut visible = chips.iter().filter_map(|(entity, chip, clip)| {
            let DossierControl::Details(scope) = &chip.control else {
                return None;
            };
            (tree.retainable(entity, &policy)
                && !matches!(clip, Some(CalculatedClip::FullyClipped)))
            .then_some((entity, scope.clone()))
        });
        let selected =
            visible
                .next()
                .filter(|_| visible.next().is_none())
                .filter(|(entity, scope)| {
                    !presentation.details_open
                        && tree.tabbable(*entity, &policy)
                        && context.admits(&DossierControl::Details(scope.clone()), &view)
                });
        receipt.0 = Some((
            request.0,
            match selected {
                Some((entity, scope)) => {
                    commands.trigger(PrivateEvidenceActivate {
                        entity,
                        scope: scope.clone(),
                        sequence: request.0,
                    });
                    EvidenceRouteResult::Pending(scope)
                }
                None => EvidenceRouteResult::Finished(Err("control_stale_or_unavailable")),
            },
        ));
    }
}

fn private_evidence_activate(
    event: On<PrivateEvidenceActivate>,
    selection: EvidenceSelection,
    mut refusal: DossierRefusal,
    mut requests: MessageWriter<DossierControl>,
    mut subjects: MessageWriter<SubjectPageRequest>,
    mut receipt: ResMut<ArchiveEvidenceReceipt>,
) {
    if !receipt.pending(event.sequence, &event.scope) {
        return;
    }
    let EvidenceSelection {
        context,
        view,
        tree,
        policy,
        chips,
        ..
    } = selection;
    let eligible = chips.get(event.entity).is_ok_and(|(_, chip, clip)| {
        chip.control == DossierControl::Details(event.scope.clone())
            && tree.tabbable(event.entity, &policy)
            && !matches!(clip, Some(CalculatedClip::FullyClipped))
    });
    let control = DossierControl::OpenDetails(event.scope.clone(), event.sequence);
    if !eligible {
        refusal.reject();
        receipt.finish(
            event.sequence,
            &event.scope,
            Err("ordinary_handler_refused"),
        );
    } else if !dispatch_control(
        &control,
        &context,
        &view,
        &mut refusal,
        &mut requests,
        &mut subjects,
    ) {
        receipt.finish(
            event.sequence,
            &event.scope,
            Err("ordinary_handler_refused"),
        );
    }
}

fn on_place_chip_click(
    click: On<PointerClick>,
    chips: Query<&PlaceChipNode>,
    context: DossierReadContext,
    view: Res<DossierPageView>,
    mut refusal: DossierRefusal,
    mut requests: MessageWriter<DossierControl>,
    mut subjects: MessageWriter<SubjectPageRequest>,
) {
    if let Ok(chip) = chips.get(click.entity) {
        dispatch_control(
            &chip.control,
            &context,
            &view,
            &mut refusal,
            &mut requests,
            &mut subjects,
        );
    }
}
fn keyboard_activate(
    event: On<ObserverKeyboardActivate>,
    chips: Query<&PlaceChipNode>,
    context: DossierReadContext,
    view: Res<DossierPageView>,
    mut refusal: DossierRefusal,
    mut requests: MessageWriter<DossierControl>,
    mut subjects: MessageWriter<SubjectPageRequest>,
) {
    let Ok(chip) = chips.get(event.entity) else {
        return;
    };
    if event.context != chip.control.scope().observer {
        refusal.reject();
        return;
    }
    dispatch_control(
        &chip.control,
        &context,
        &view,
        &mut refusal,
        &mut requests,
        &mut subjects,
    );
}

type DossierFocusOwners = Or<(With<PlaceChipNode>, With<WikiWayInNode>, With<DossierZone>)>;
fn focus_eligibility(
    context: DossierReadContext,
    view: Res<DossierPageView>,
    mut targets: Query<
        (
            &mut ObserverFocusTarget,
            Option<&PlaceChipNode>,
            Option<&WikiWayInNode>,
        ),
        DossierFocusOwners,
    >,
) {
    let identity = &context.identity;
    if !(identity.campaign.is_changed()
        || identity.refresh.is_changed()
        || identity.selected.is_changed()
        || context.projection.is_changed()
        || context.fetch.is_changed()
        || view.is_changed()
        || targets.iter_mut().any(|(target, _, _)| target.is_changed())
        || identity
            .observer
            .as_ref()
            .is_some_and(DetectChanges::is_changed)
        || identity
            .frame
            .as_ref()
            .is_some_and(DetectChanges::is_changed)
        || context.ui.as_ref().is_some_and(DetectChanges::is_changed)
        || context.position.is_changed())
    {
        return;
    }
    for (mut target, chip, way_in) in &mut targets {
        let mut next = target.clone();
        if let Some(_way_in) = way_in {
            // The wiki way-in is painted only on an installed, admitted page,
            // the county's or a subject's; it stays focusable exactly while
            // the dossier is showing. Its observation context was bound at
            // spawn.
            next.available = context.visible();
        } else if let Some(chip) = chip {
            next.context.clone_from(&chip.control.scope().observer);
            next.available = context.admits(&chip.control, &view);
        } else {
            next.available = context.visible()
                && match (&identity.observer, &next.context) {
                    (Some(session), Some(scope)) => session.accepts(scope),
                    (None, None) => true,
                    _ => false,
                };
        }
        target.set_if_neq(next);
    }
}
fn on_place_chip_over(
    over: On<PointerOver>,
    mut chips: Query<&mut BorderColor, With<PlaceChipNode>>,
) {
    if let Ok(mut border) = chips.get_mut(over.entity) {
        *border = BorderColor::all(palette::GOLD);
    }
}
fn on_place_chip_out(out: On<PointerOut>, mut chips: Query<(&mut BorderColor, &PlaceChipNode)>) {
    if let Ok((mut border, chip)) = chips.get_mut(out.entity) {
        *border = BorderColor::all(chip.base_border);
    }
}

#[derive(SystemParam)]
pub(super) struct DossierWriteState<'w> {
    pub(super) view: ResMut<'w, DossierPageView>,
    pub(super) projection: ResMut<'w, ActiveCountyDossier>,
    pub(super) fetch: ResMut<'w, DossierFetchState>,
    pub(super) presentation: ResMut<'w, DossierPresentation>,
}

/// An earned organizer subject enters the same reader, period scope, and card pipeline.
fn open_organizer_archive(
    request: On<OrganizerArchiveRequested>,
    organizer: Res<OrganizerClient>,
    identity: DossierReadIdentity,
    mut outputs: DossierWriteState,
    mut origin: ResMut<OrganizerArchiveOrigin>,
    mut navigation: Option<ResMut<ArchiveNavigation>>,
) {
    let Some(view) = &organizer.view else {
        return;
    };
    let Some(session) = &identity.observer else {
        return;
    };
    if !session.organizer_enabled || session.campaign != identity.campaign.0 {
        return;
    }
    origin.0 = Some(session.campaign);
    let (kind, id, label) = match request.target {
        OrganizerArchiveTarget::Browse => {
            *outputs.view = DossierPageView::Card;
            *outputs.presentation = DossierPresentation::default();
            outputs.projection.0 = None;
            *outputs.fetch = DossierFetchState::Idle;
            if let Some(navigation) = navigation.as_deref_mut() {
                navigation.opened(&outputs.view);
            }
            return;
        }
        OrganizerArchiveTarget::Collective => (
            ArchiveSubjectKind::Organization,
            view.actor_id,
            view.organization_label.clone(),
        ),
        OrganizerArchiveTarget::Workplace => (
            ArchiveSubjectKind::Workplace,
            view.workplace_id,
            view.workplace_label.clone(),
        ),
        OrganizerArchiveTarget::PartnerOrganization(id) => {
            let Some(label) = disclosed_organization(view, id) else {
                return;
            };
            (ArchiveSubjectKind::Organization, id, label.into())
        }
    };
    let Some(mut scope) = identity.scope(&DossierPageView::Card) else {
        return;
    };
    let Ok(target) = ArchivePageRef::try_new(kind, id.to_string()) else {
        return;
    };
    scope.subject = target;
    *outputs.view = DossierPageView::Subject(Box::new(SubjectPageRequest {
        scope,
        kind: kind.as_str().into(),
        id: id.to_string(),
        label: Some(label),
    }));
    *outputs.presentation = DossierPresentation::default();
    outputs.projection.0 = None;
    *outputs.fetch = DossierFetchState::Idle;
    if let Some(navigation) = navigation.as_deref_mut() {
        navigation.opened(&outputs.view);
    }
}

fn sync_organizer_return(
    mut origin: ResMut<OrganizerArchiveOrigin>,
    session: Option<Res<ObserverSession>>,
    position: Navigation,
    mut requests: MessageReader<ObserverCommand>,
    mut navigation: Query<&mut Node, With<OrganizerArchiveReturn>>,
) {
    let mut generic_archive = false;
    for request in requests.read() {
        generic_archive |= matches!(request, ObserverCommand::Archive);
    }
    let retains_origin = session
        .as_ref()
        .is_some_and(|session| session.organizer_enabled && origin.0 == Some(session.campaign))
        && position.shows_dossier();
    if generic_archive || !retains_origin {
        origin.0 = None;
    }
    let visible = origin.0.is_some() && position.world_live();
    for mut node in &mut navigation {
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

/// Accepted Archive routes update the local subject path, shared visit history and the
/// pending evidence receipt.
#[derive(SystemParam)]
struct DossierNavigationState<'w> {
    navigation: Option<ResMut<'w, ArchiveNavigation>>,
    history: Option<ResMut<'w, NavigationHistory>>,
    receipt: Option<ResMut<'w, ArchiveEvidenceReceipt>>,
}

fn apply_page_requests(
    mut requests: MessageReader<DossierControl>,
    identity: DossierReadIdentity,
    outputs: DossierWriteState,
    position: Navigation,
    mut refusal: DossierRefusal,
    navigation_state: DossierNavigationState,
) {
    let DossierNavigationState {
        mut navigation,
        mut history,
        mut receipt,
    } = navigation_state;
    let DossierWriteState {
        mut view,
        mut projection,
        fetch: mut state,
        mut presentation,
    } = outputs;
    for control in requests.read() {
        // Reuse the same admission function without overlapping mutable resource borrows.
        let admitted = admitted_control(
            control,
            &identity,
            &projection,
            &state,
            position.snapshot(),
            &view,
        );
        if let DossierControl::OpenDetails(scope, sequence) = control {
            let Some(receipt) = receipt.as_deref_mut() else {
                continue;
            };
            if !receipt.pending(*sequence, scope) {
                continue;
            }
            let result = if admitted && !presentation.details_open {
                presentation.details_open = true;
                if let Some(history) = history.as_deref_mut() {
                    history.accepted();
                }
                Ok(())
            } else {
                refusal.reject();
                Err("ordinary_handler_refused")
            };
            receipt.finish(*sequence, scope, result);
            continue;
        }
        if !admitted {
            refusal.reject();
            continue;
        }
        if let Some(navigation) = navigation.as_deref_mut() {
            navigation.accepted(control);
        }
        if let Some(history) = history.as_deref_mut() {
            if matches!(control, DossierControl::Back(_)) {
                history.closed_detail();
            } else {
                history.accepted();
            }
        }
        match control {
            DossierControl::Link(request) => {
                *view = DossierPageView::Subject(Box::new(request.clone()));
                *presentation = DossierPresentation::default();
            }
            DossierControl::Back(_) => {
                *view = DossierPageView::Card;
                *presentation = DossierPresentation::default();
            }
            DossierControl::More(_, cursor) => presentation.cursor = Some(cursor.clone()),
            DossierControl::First(_) => presentation.cursor = None,
            DossierControl::Details(_) => {
                presentation.details_open = !presentation.details_open;
                presentation.technical_open = false;
                continue;
            }
            DossierControl::Technical(_) => {
                presentation.technical_open = !presentation.technical_open;
                continue;
            }
            DossierControl::OpenDetails(_, _) => unreachable!("private opens are handled above"),
        }
        projection.0 = None;
        *state = DossierFetchState::Idle;
    }
}

type DossierRoots<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Visibility,
        &'static mut Node,
        &'static mut BackgroundColor,
        &'static mut BorderColor,
        &'static mut BoxShadow,
    ),
    With<DossierCardRoot>,
>;

fn repaint_dossier_card(
    mut commands: Commands,
    context: DossierReadContext,
    view: Res<DossierPageView>,
    presentation: Res<DossierPresentation>,
    zones: Query<(Entity, &DossierZone)>,
    mut roots: DossierRoots,
    mut sections: Query<(&DossierSection, &mut Node), Without<DossierCardRoot>>,
) {
    let Ok((root, mut visibility, mut node, mut background, mut border, mut shadow)) =
        roots.single_mut()
    else {
        return;
    };
    if context.ui.as_ref().is_some_and(DetectChanges::is_added) {
        commands.entity(root).insert(ObserverRegion::Log);
        node.right = Val::Auto;
        node.bottom = Val::Auto;
        node.min_width = Val::Auto;
        node.max_width = Val::Auto;
        node.overflow = Overflow::scroll_y();
        node.border = UiRect::left(px(2));
        node.border_radius = BorderRadius::ZERO;
        *background = BackgroundColor(crate::observer_theme::PANEL);
        *border = BorderColor::all(crate::observer_theme::PAPER);
        *shadow = BoxShadow::default();
    }
    if !context.visible() {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    }
    let became_visible = *visibility != Visibility::Visible;
    visibility.set_if_neq(Visibility::Visible);
    let identity = &context.identity;
    if !(became_visible
        || context.projection.is_changed()
        || context.fetch.is_changed()
        || view.is_changed()
        || presentation.is_changed()
        || identity.selected.is_changed()
        || identity.refresh.is_changed()
        || identity.campaign.is_changed()
        || identity
            .observer
            .as_ref()
            .is_some_and(DetectChanges::is_changed)
        || identity
            .frame
            .as_ref()
            .is_some_and(DetectChanges::is_changed))
    {
        return;
    }
    paint_zones(&mut commands, &context, &view, &presentation, &zones);
    let read = context
        .projection
        .0
        .as_ref()
        .filter(|installed| identity.admits(installed, &view))
        .map(|installed| &installed.read);
    for (section, mut node) in &mut sections {
        let populated = match section.0 {
            DossierZone::Places => read
                .and_then(dossier::retained_page)
                .is_some_and(|page| !page.links.is_empty()),
            DossierZone::Chronicle => presentation.details_open && read.is_some(),
            _ => false,
        };
        node.display = if populated {
            Display::Flex
        } else {
            Display::None
        };
    }
}

fn paint_zones(
    commands: &mut Commands,
    context: &DossierReadContext,
    view: &DossierPageView,
    presentation: &DossierPresentation,
    zones: &Query<(Entity, &DossierZone)>,
) {
    let identity = &context.identity;
    let installed = context
        .projection
        .0
        .as_ref()
        .filter(|installed| identity.admits(installed, view));
    let read = installed.map(|installed| &installed.read);
    let page = read.and_then(dossier::retained_page);
    for (entity, zone) in zones {
        match zone {
            DossierZone::Title => {
                commands.entity(entity).insert(ObserverFocusTarget::reading(
                    identity.observer.as_ref().map(|session| session.context()),
                ));
                let fallback = match *view {
                    DossierPageView::Card => {
                        selected_county_name(identity).unwrap_or("County Archive")
                    }
                    DossierPageView::Subject(_) => "Archive subject",
                };
                set_line(
                    commands,
                    entity,
                    page.map_or(fallback, |page| &page.title).into(),
                    palette::BONE,
                    24.0,
                    ObserverFontRole::Display,
                );
            }
            DossierZone::Question => set_line(
                commands,
                entity,
                page.map_or_else(
                    || {
                        if context.ui.is_some() {
                            "Which cited observations are available at this period?".into()
                        } else {
                            DOSSIER_DECISION_QUESTION.into()
                        }
                    },
                    |page| page.question.clone(),
                ),
                palette::GOLD,
                13.0,
                ObserverFontRole::Body,
            ),
            DossierZone::DualTick => {
                set_segments(commands, entity, &status_segments(&context.fetch, read));
                // The way-in stands right under the header, above the signals
                // and the places, so a long page never pushes it out of sight.
                place_wiki_way_in(commands, entity, view, installed, identity);
            }
            DossierZone::Signals => {
                let rows = page.map_or_else(Vec::new, |page| {
                    page.signals
                        .iter()
                        .map(|signal| {
                            dossier_compose::retained_signal_segments(
                                signal,
                                presentation.signal_detail(),
                            )
                        })
                        .collect()
                });
                set_segment_rows(commands, entity, &rows);
            }
            DossierZone::Places => {
                if let (Some(installed), Some(page)) = (installed, page) {
                    set_chips(commands, entity, &page.links, &installed.scope);
                } else {
                    commands.entity(entity).despawn_related::<Children>();
                }
            }
            DossierZone::Chronicle => {
                let rows =
                    read.filter(|_| presentation.details_open)
                        .map_or_else(Vec::new, |read| {
                            if presentation.technical_open {
                                technical_evidence_rows(read)
                            } else {
                                evidence_rows(read)
                            }
                        });
                set_segment_rows(commands, entity, &rows);
            }
            DossierZone::Actions => paint_actions(
                commands,
                entity,
                installed,
                matches!(view, DossierPageView::Subject(_))
                    .then(|| identity.scope(view))
                    .flatten()
                    .as_ref(),
                presentation,
                context.ui.is_some(),
            ),
        }
    }
}

fn evidence_rows(read: &ArchiveDossierRead) -> Vec<Vec<DossierSegment>> {
    let mut rows = vec![vec![chronicle_header(&read.state)]];
    let Some(page) = dossier::retained_page(read) else {
        return rows;
    };
    rows.push(vec![DossierSegment {
        text: format!("Content observed at period {}; published at period {}. Source: retained Archive publication. Exact citations are available in Technical evidence.",
            page.content_source.tick(), page.effective_tick), tone: DossierTone::Dim,
    }]);
    let mut periods: Vec<_> = page
        .changes
        .changes
        .iter()
        .map(|change| change.publication_tick)
        .collect();
    periods.dedup();
    for period in periods {
        rows.push(vec![DossierSegment {
            text: format!("A retained publication changed at period {period}. Historical field labels are unavailable; inspect the exact changes in Technical evidence."),
            tone: DossierTone::BoneDim,
        }]);
    }
    rows
}

fn technical_evidence_rows(read: &ArchiveDossierRead) -> Vec<Vec<DossierSegment>> {
    let mut rows = vec![vec![chronicle_header(&read.state)]];
    let Some(page) = dossier::retained_page(read) else {
        return rows;
    };
    rows.extend(
        page.changes
            .changes
            .iter()
            .map(dossier_compose::chronicle_row_segments),
    );
    rows.push(vec![DossierSegment {
        text: format!(
            "Content observed at period {}; published at period {}.\nRevision {}\nContent SHA256 {}",
            page.content_source.tick(),
            page.effective_tick,
            crate::dossier::hex_bytes(page.revision_id),
            crate::dossier::hex_bytes(page.content_sha256)
        ),
        tone: DossierTone::Dim,
    }]);
    rows.push(vec![DossierSegment {
        text: format!("Original publication\n{}", page.markdown),
        tone: DossierTone::BoneDim,
    }]);
    for citation in &page.citations {
        rows.push(vec![DossierSegment {
            text: format!("{}; {}", citation.source_id(), citation.locator()),
            tone: DossierTone::Dim,
        }]);
    }
    rows
}

fn status_segments(
    state: &DossierFetchState,
    read: Option<&ArchiveDossierRead>,
) -> Vec<DossierSegment> {
    let Some(read) = read else {
        let (text, tone) = match state {
            DossierFetchState::Idle => (
                "No cited observation is installed.".into(),
                DossierTone::Dim,
            ),
            DossierFetchState::WaitingForObservation => (
                "Waiting for the selected period's committed observation.".into(),
                DossierTone::Dim,
            ),
            DossierFetchState::InFlight { .. } => {
                ("Reading cited observations...".into(), DossierTone::Dim)
            }
            DossierFetchState::Failed(DossierFetchError::ReaderAbsent(_)) => {
                ("Archive reader not configured".into(), DossierTone::Dim)
            }
            DossierFetchState::Failed(error) => (error.to_string(), DossierTone::Crimson),
        };
        return vec![DossierSegment { text, tone }];
    };
    let verified = dossier::verified_tick(read);
    let mut segments = vec![DossierSegment {
        text: format!(
            "Viewing period {} · durable period {}\n{}",
            read.scope.tick(),
            read.durable_tick,
            verified.map_or_else(
                || dossier::availability_label(read).to_owned(),
                |tick| format!("Archive verified through {tick}"),
            )
        ),
        tone: if verified.is_some() {
            DossierTone::Gold
        } else {
            DossierTone::Crimson
        },
    }];
    if let Some(page) =
        dossier::retained_page(read).filter(|page| page.effective_tick != read.scope.tick())
    {
        segments.push(DossierSegment {
            text: format!("\nContent last published at period {}", page.effective_tick),
            tone: DossierTone::Dim,
        });
    }
    segments
}

/// The name the atlas gives the selected county.
fn selected_county_name<'a>(identity: &'a DossierReadIdentity) -> Option<&'a str> {
    identity
        .selected
        .0
        .and_then(|index| identity.atlas.as_ref()?.county(index))
        .map(|county| county.name)
}

/// The installed dossier's way-in to the wiki page of its subject: the
/// county of the county's own dossier, by its five-digit FIPS code, or the
/// subject of a subject page. The wiki reads at its own committed
/// observation, so only the exact subject identity and a label cross the
/// boundary: the subject page's retained label, or for the county its
/// retained title, else the name the atlas gives it.
fn wiki_way_in(
    view: &DossierPageView,
    installed: Option<&InstalledDossier>,
    county_name: Option<&str>,
) -> Option<WikiPageRequested> {
    let installed = installed?;
    let (subject, label) = match view {
        DossierPageView::Subject(request) => (request.target()?, request.label.clone()),
        DossierPageView::Card => (
            installed.scope.subject.clone(),
            dossier::retained_page(&installed.read)
                .map(|page| page.title.clone())
                .or_else(|| county_name.map(str::to_owned)),
        ),
    };
    WikiPageTarget::new(subject.kind(), subject.id().to_owned(), label)
        .map(|target| WikiPageRequested { target })
}

/// Replace the dossier's way-in: the stale control leaves, and a new one, where
/// the installed dossier has a way-in, takes its place right after `header`
/// among the card's own rows. The control is a row of the card itself, so it
/// needs no container of its own.
fn place_wiki_way_in(
    commands: &mut Commands,
    header: Entity,
    view: &DossierPageView,
    installed: Option<&InstalledDossier>,
    identity: &DossierReadIdentity,
) {
    let request = wiki_way_in(view, installed, selected_county_name(identity));
    let focus = installed.and_then(|read| read.scope.observer.clone());
    let fresh = request
        .as_ref()
        .map(|request| spawn_wiki_way_in(commands, request, focus));
    commands.queue(move |world: &mut World| {
        let mut way_ins = world.query_filtered::<Entity, With<WikiWayInNode>>();
        let stale: Vec<Entity> = way_ins
            .iter(world)
            .filter(|entity| Some(*entity) != fresh)
            .collect();
        for entity in stale {
            world.entity_mut(entity).despawn();
        }
        let Some(fresh) = fresh else {
            return;
        };
        let Some(card) = world.get::<ChildOf>(header).map(ChildOf::parent) else {
            world.entity_mut(fresh).despawn();
            return;
        };
        let after_header = world
            .get::<Children>(card)
            .and_then(|rows| rows.iter().position(|row| row == header))
            .map_or(0, |index| index + 1);
        world
            .entity_mut(card)
            .insert_children(after_header, &[fresh]);
    });
}

/// Spawn the wiki way-in control. It answers the keyboard and the pointer
/// alike, and it keeps its own width in the card's column.
fn spawn_wiki_way_in(
    commands: &mut Commands,
    request: &WikiPageRequested,
    focus: Option<ObservationContext>,
) -> Entity {
    commands
        .spawn((
            Node {
                padding: UiRect::axes(px(8), px(4)),
                border: UiRect::bottom(px(1)),
                align_self: AlignSelf::FlexStart,
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(palette::MUTED_DARK.with_alpha(0.85)),
            BorderColor::all(WAY_IN_BORDER),
            ObserverFocusTarget::action(focus),
            WikiWayInNode {
                request: request.clone(),
            },
            DeclaredSurface::new(CARD_SURFACE),
        ))
        .observe(on_wiki_way_in_click)
        .observe(on_wiki_way_in_over)
        .observe(on_wiki_way_in_out)
        .with_child((
            Text::new("Archive wiki"),
            TextColor(palette::BONE),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            ObserverFontRole::Body,
            DeclaredSurface::new(CARD_SURFACE),
        ))
        .id()
}

fn paint_actions(
    commands: &mut Commands,
    entity: Entity,
    installed: Option<&InstalledDossier>,
    back_scope: Option<&DossierRequestScope>,
    presentation: &DossierPresentation,
    observer: bool,
) {
    commands.entity(entity).despawn_related::<Children>();
    if let Some(scope) = back_scope {
        spawn_control(
            commands,
            entity,
            "Back to county".into(),
            DossierControl::Back(scope.clone()),
        );
    }
    if let Some(installed) = installed {
        let scope = &installed.scope;
        if let Some(page) = dossier::retained_page(&installed.read) {
            spawn_control(
                commands,
                entity,
                if presentation.details_open {
                    "Hide evidence"
                } else {
                    "Evidence and changes"
                }
                .into(),
                DossierControl::Details(scope.clone()),
            );
            if presentation.details_open {
                spawn_control(
                    commands,
                    entity,
                    if presentation.technical_open {
                        "Hide technical evidence"
                    } else {
                        "Technical evidence"
                    }
                    .into(),
                    DossierControl::Technical(scope.clone()),
                );
                if let Some(cursor) = &page.changes.next_cursor {
                    spawn_control(
                        commands,
                        entity,
                        "More changes".into(),
                        DossierControl::More(scope.clone(), cursor.clone()),
                    );
                }
                if presentation.cursor.is_some() {
                    spawn_control(
                        commands,
                        entity,
                        "First changes".into(),
                        DossierControl::First(scope.clone()),
                    );
                }
            }
        }
    }
    commands.entity(entity).with_child((
        Text::new(if observer {
            "READ-ONLY ARCHIVE"
        } else {
            INVESTIGATE_SEALED_CHIP
        }),
        TextColor(palette::DIM),
        TextFont {
            font_size: FontSize::Px(11.0),
            ..default()
        },
        ObserverFontRole::Body,
        DeclaredSurface::new(CARD_SURFACE),
    ));
}

type AddedCardNodes<'w, 's> = Query<
    'w,
    's,
    (&'static DeclaredSurface, &'static mut Node, Has<Text>),
    (Added<Node>, Without<DossierCardRoot>),
>;

/// Apply observer typography to rendered card entities without changing the
/// shared Archive composition or the player-action conformance contract.
fn polish_observer_card(
    mut texts: Query<(&DeclaredSurface, &mut TextColor), Changed<TextColor>>,
    mut nodes: AddedCardNodes,
    mut lines: Query<(&DeclaredSurface, &mut Text), Changed<Text>>,
    mut spans: Query<(&DeclaredSurface, &mut TextSpan), Changed<TextSpan>>,
) {
    use crate::observer_theme as theme;
    fn supported_glyphs(value: &str) -> String {
        value
            .replace('·', "|")
            .replace('…', "...")
            .replace(['—', '–'], "-")
            .replace('→', ">")
            .replace('←', "<")
            .replace('φ', "phi")
    }
    for (surface, mut text) in &mut lines {
        if surface.id == CARD_SURFACE && !text.0.is_ascii() {
            let next = supported_glyphs(&text.0);
            if text.0 != next {
                text.0 = next;
            }
        }
    }
    for (surface, mut span) in &mut spans {
        if surface.id == CARD_SURFACE && !span.0.is_ascii() {
            let next = supported_glyphs(&span.0);
            if span.0 != next {
                span.0 = next;
            }
        }
    }
    for (surface, mut color) in &mut texts {
        if surface.id != CARD_SURFACE {
            continue;
        }
        let next = if color.0 == palette::DIM || color.0 == palette::BONE.with_alpha(0.7) {
            theme::GRAY
        } else if color.0 == palette::BONE {
            theme::PAPER
        } else if color.0 == palette::GOLD {
            theme::YELLOW
        } else if color.0 == palette::CRIMSON {
            theme::RED
        } else {
            color.0
        };
        if color.0 != next {
            color.0 = next;
        }
    }
    for (surface, mut node, text) in &mut nodes {
        if surface.id == CARD_SURFACE {
            node.flex_shrink = 0.0;
            if !text {
                node.min_width = px(0);
            }
            node.max_width = percent(100);
        }
    }
}

/// Wires the dossier card's resource family and systems into an `App`.
pub struct DossierCardPlugin;

impl Plugin for DossierCardPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ObserverFocusPolicy>()
            .init_resource::<ArchiveNavigation>()
            .add_message::<OpenArchiveEvidence>()
            .init_resource::<ArchiveEvidenceReceipt>()
            .add_message::<SubjectPageRequest>()
            .add_message::<DossierControl>()
            .add_message::<ObserverCommand>()
            .init_resource::<DossierPresentation>()
            .init_resource::<OrganizerArchiveOrigin>()
            .init_resource::<DossierCampaignId>()
            .add_observer(open_organizer_archive)
            .init_resource::<ActiveCountyDossier>()
            .init_resource::<DossierPageView>()
            .init_resource::<DossierFetchState>()
            .init_resource::<DossierRefresh>()
            .add_observer(keyboard_activate)
            .add_observer(private_evidence_activate)
            .add_message::<WikiPageRequested>()
            .add_observer(wiki_way_in_activate)
            .add_systems(
                PreUpdate,
                focus_eligibility.in_set(ObserverFocusSystems::Eligibility),
            )
            .add_systems(Startup, spawn_dossier_card)
            .add_systems(
                Update,
                (
                    navigation::restore,
                    drive_dossier_fetch,
                    collect_dossier_fetch,
                    open_archive_evidence,
                    apply_page_requests.in_set(ArchiveEvidenceApplied),
                    sync_organizer_return,
                    repaint_dossier_card,
                    polish_observer_card
                        .run_if(resource_exists::<crate::observer_ui::ObserverUiState>),
                )
                    .chain()
                    .after(ObserverSet::Install)
                    .before(ObserverSet::Paint),
            );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::navigation::Workspace;
    use crate::navigation::{support, MapRail, NavigationSnapshot, Place};
    use crate::observer::Perspective;
    use crate::observer_ui::ObserverCommand;
    use crate::test_support::EnvVarGuard;
    use babylon_persistence::archive_revision::{
        ArchiveChangePage, ArchiveDossierPage, ArchiveDossierPending, ArchiveDossierState,
    };
    use babylon_persistence::observer_reader::{ObserverEconomySnapshot, ObserverVisibility};
    use babylon_persistence::{ArchiveCitation, ArchiveSignal};
    use bevy::text::LineBreak;
    use uuid::Uuid;

    fn subject(kind: ArchiveSubjectKind, id: &str) -> ArchivePageRef {
        ArchivePageRef::try_new(kind, id.into())
            .expect("the authored fixture satisfies the constructor invariants")
    }
    pub(super) fn frame(session: &ObserverSession, hash: &str) -> ObserverFrame {
        ObserverFrame(
            Some(ObserverEconomySnapshot {
                campaign_id: session.campaign.as_uuid().to_string(),
                resolve_tick: session.viewed_tick,
                foundation_digest: "foundation".into(),
                nominal_world_hash: None,
                tick_content_hash: Some(hash.into()),
                envelope_digest: None,
                visibility: ObserverVisibility::FullObserver,
                counties: vec![],
                production: None,
            }),
            None,
        )
    }
    pub(super) fn installed(session: &ObserverSession, hash: &str) -> InstalledDossier {
        let read_scope =
            dossier::observation_scope(session.campaign, session.viewed_tick, Some(hash))
                .expect("the fixture call `observation_scope` succeeds for the authored inputs");
        let subject = subject(ArchiveSubjectKind::County, "26163");
        let page = ArchiveDossierPage {
            revision_id: [1; 32],
            effective_tick: 1,
            content_source: read_scope.clone(),
            title: "Wayne County".into(),
            question: "Retained question?".into(),
            signals: vec![signal()],
            markdown: "Exact retained narrative".into(),
            content_sha256: [2; 32],
            citations: vec![],
            atoms: vec![],
            links: vec![ArchiveDossierLink {
                target: self::subject(ArchiveSubjectKind::Place, "2622000"),
                retained_label: Some("Retained Detroit".into()),
                target_state: ArchiveLinkedPageState::KnownReady,
            }],
            changes: ArchiveChangePage {
                coverage_from_tick: 1,
                changes: vec![],
                next_cursor: None,
            },
        };
        InstalledDossier {
            scope: DossierRequestScope {
                campaign: session.campaign,
                county_geoid: "26163".into(),
                refresh_generation: 0,
                observer: Some(session.context()),
                read_scope: read_scope.clone(),
                subject: subject.clone(),
            },
            read: ArchiveDossierRead {
                scope: read_scope,
                subject,
                durable_tick: session.durable_tick,
                processed_tick: session.durable_tick,
                state: ArchiveDossierState::Ready {
                    page,
                    verified_through_tick: session.viewed_tick,
                },
            },
        }
    }
    fn signal() -> ArchiveSignal {
        ArchiveSignal::try_new(
            "jobs".into(),
            "Original jobs label".into(),
            "1469 annual average jobs".into(),
            ArchiveCitation::try_new("observed-source".into(), "exact/locator".into())
                .expect("the authored fixture satisfies the constructor invariants"),
        )
        .expect("the authored fixture satisfies the constructor invariants")
    }
    pub(super) fn page_mut(installed: &mut InstalledDossier) -> &mut ArchiveDossierPage {
        match &mut installed.read.state {
            ArchiveDossierState::Ready { page, .. } => page,
            _ => panic!("ready fixture"),
        }
    }
    pub(super) fn chip_app() -> (App, Entity, SubjectPageRequest) {
        let campaign = CampaignId::from_uuid(Uuid::nil());
        let mut session = ObserverSession::new(campaign);
        session.ready(1, Some("a".repeat(64)));
        assert!(session.installed(&session.context()));
        let frame = frame(&session, &"a".repeat(64));
        let installed = installed(&session, &"a".repeat(64));
        let scope = installed.scope.clone();
        let links = dossier::retained_page(&installed.read)
            .expect("the fixture call `retained_page` succeeds for the authored inputs")
            .links
            .clone();
        let request = chip_request(&links[0], &scope);
        let atlas = CountyAtlas::parse(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/map/county_atlas.bin"
        )))
        .expect("the authored literal parses as the declared type");
        let selected = SelectedCounty(atlas.index_of_fips("26163"));
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
        ))
        .insert_resource(atlas)
        .insert_resource(selected)
        .insert_resource(session)
        .insert_resource(frame)
        .insert_resource(DossierCampaignId(campaign))
        .init_resource::<ObserverUiState>()
        .insert_resource(ActiveCountyDossier(Some(installed)))
        .init_resource::<DossierRefresh>()
        .init_resource::<DossierFetchState>()
        .init_resource::<DossierPageView>()
        .init_resource::<DossierPresentation>()
        .init_resource::<ObserverFeedback>()
        .add_message::<SubjectPageRequest>()
        .add_message::<DossierControl>()
        .add_observer(keyboard_activate)
        .add_observer(private_evidence_activate)
        .add_systems(Startup, move |mut commands: Commands| {
            let zone = commands.spawn((Node::default(), TabGroup::new(20))).id();
            set_chips(&mut commands, zone, &links, &scope);
        })
        .add_systems(PreUpdate, focus_eligibility)
        .add_systems(Update, apply_page_requests.in_set(ArchiveEvidenceApplied));
        support::place_at(
            &mut app,
            NavigationSnapshot::in_game_at(Place::Map(MapRail::Dossier)),
        );
        app.update();
        app.update();
        let entity = app
            .world_mut()
            .query_filtered::<Entity, With<PlaceChipNode>>()
            .single(app.world())
            .expect("the fixture holds exactly one matching row");
        (app, entity, request)
    }

    fn assert_inflight_reentry(app: &mut App, scope: &DossierRequestScope) {
        use crate::organizer::ui::OrganizerAction;
        let pending = AsyncComputeTaskPool::get().spawn(std::future::pending());
        *app.world_mut().resource_mut::<DossierFetchState>() = DossierFetchState::InFlight {
            scope: scope.clone(),
            task: pending,
        };
        app.world_mut().write_message(OrganizerAction::Open);
        app.update();
        app.world_mut()
            .write_message(OrganizerAction::ArchiveWorkplace);
        app.update();
        assert!(
            matches!(
                *app.world().resource::<DossierFetchState>(),
                DossierFetchState::InFlight { .. }
            ),
            "reentry must replace a canceled same-context read"
        );
    }

    fn assert_stale_completion_refused(app: &mut App, expected: &InstalledDossier) {
        use bevy::ecs::system::RunSystemOnce;
        let stale = expected.clone();
        let scope = stale.scope.clone();
        let task = AsyncComputeTaskPool::get().spawn(async move { Ok(stale) });
        *app.world_mut().resource_mut::<DossierFetchState>() =
            DossierFetchState::InFlight { scope, task };
        app.world_mut().resource_mut::<DossierRefresh>().bump();
        app.world_mut()
            .run_system_once(collect_dossier_fetch)
            .expect("collector runs");
        assert!(app.world().resource::<ActiveCountyDossier>().0.is_none());
        assert!(matches!(
            *app.world().resource::<DossierFetchState>(),
            DossierFetchState::Idle
        ));
    }

    #[test]
    fn organizer_archive_reentry_keeps_or_refetches_the_admitted_workplace() {
        use crate::organizer::ui::tests as organizer_ui_tests;
        let env = EnvVarGuard::lock("BABYLON_READER_DSN");
        env.remove();
        let (mut app, _focus, draft) = organizer_ui_tests::dossier_navigation_fixture();
        {
            let mut session = app.world_mut().resource_mut::<ObserverSession>();
            session.set_perspective(Perspective::PlayerKnowledge);
            session.ready(3, Some("a".repeat(64)));
            let context = session.context();
            assert!(session.installed(&context));
        }
        app.world_mut()
            .resource_mut::<OrganizerClient>()
            .view
            .as_mut()
            .expect("fixture view")
            .period = 3;
        let context = app.world().resource::<ObserverSession>().context();
        let campaign = app.world().resource::<ObserverSession>().campaign;
        let mut snapshot = frame(app.world().resource::<ObserverSession>(), &"a".repeat(64));
        snapshot.0.as_mut().expect("fixture frame").visibility = ObserverVisibility::KnownPreview;
        let county = app
            .world()
            .resource::<CountyAtlas>()
            .index_of_fips("26163")
            .expect("fixture county");
        app.world_mut().resource_mut::<SelectedCounty>().0 = Some(county);
        app.insert_resource(DossierCampaignId(campaign))
            .insert_resource(snapshot)
            .init_resource::<ActiveCountyDossier>()
            .init_resource::<DossierFetchState>()
            .init_resource::<DossierRefresh>()
            .init_resource::<DossierPageView>()
            .init_resource::<DossierPresentation>()
            .init_resource::<OrganizerArchiveOrigin>()
            .add_observer(open_organizer_archive)
            .add_systems(Update, drive_dossier_fetch.after(ObserverSet::Install));
        app.world_mut()
            .write_message(OrganizerAction::ArchiveWorkplace);
        app.update();
        assert_eq!(support::position(&app).workspace(), Some(Workspace::Map));
        let scope = match app.world().resource::<DossierFetchState>() {
            DossierFetchState::InFlight { scope, .. } => scope.clone(),
            other => panic!("expected workplace fetch, got {other:?}"),
        };
        assert_inflight_reentry(&mut app, &scope);
        let mut ready = installed(app.world().resource::<ObserverSession>(), &"a".repeat(64));
        ready.scope = scope.clone();
        ready.read.subject = scope.subject.clone();
        let expected = ready.clone();
        let task = AsyncComputeTaskPool::get().spawn(async move { Ok(ready) });
        *app.world_mut().resource_mut::<DossierFetchState>() =
            DossierFetchState::InFlight { scope, task };
        app.add_systems(Update, collect_dossier_fetch.after(drive_dossier_fetch));
        for _ in 0..1000 {
            app.update();
            if app.world().resource::<ActiveCountyDossier>().0.is_some() {
                break;
            }
            std::thread::yield_now();
        }
        assert_eq!(
            app.world().resource::<ActiveCountyDossier>().0.as_ref(),
            Some(&expected)
        );
        app.world_mut().write_message(OrganizerAction::Open);
        app.update();
        app.world_mut()
            .write_message(OrganizerAction::ArchiveWorkplace);
        app.update();
        let active = app.world().resource::<ActiveCountyDossier>();
        let fetch = app.world().resource::<DossierFetchState>();
        assert!(
            active.0.as_ref() == Some(&expected) || !matches!(*fetch, DossierFetchState::Idle),
            "same-context reentry must retain the admitted dossier or start a replacement read"
        );
        assert_eq!(app.world().resource::<ObserverSession>().context(), context);
        assert_eq!(app.world().resource::<SelectedCounty>().0, Some(county));
        app.world_mut().write_message(OrganizerAction::Open);
        app.update();
        assert_eq!(organizer_ui_tests::draft_debug(&app), draft);

        assert_stale_completion_refused(&mut app, &expected);
        assert_partner_archive_navigation(&mut app);
    }

    fn assert_partner_archive_navigation(app: &mut App) {
        use babylon_persistence::runtime_session::OrganizerSnapshot;
        use bevy::ecs::system::RunSystemOnce;
        let captured: OrganizerSnapshot = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../babylon-persistence/tests/fixtures/national_organizer_pending_v20.json"
        )))
        .expect("actual pending national snapshot");
        let actor_id = captured.view.aid_partners[1].actor_id;
        app.world_mut().resource_mut::<OrganizerClient>().view = Some(captured.view);
        app.world_mut().trigger(OrganizerArchiveRequested {
            target: OrganizerArchiveTarget::PartnerOrganization(actor_id),
        });
        let admitted = app
            .world_mut()
            .run_system_once(
                |identity: DossierReadIdentity, page: Res<DossierPageView>| {
                    identity.organizer_subject(&page)
                },
            )
            .expect("real reader identity");
        assert!(
            admitted,
            "retain this disclosed partner across period refresh"
        );
        let DossierPageView::Subject(request) = app.world().resource::<DossierPageView>() else {
            panic!("expected a disclosed organization page");
        };
        assert_eq!(request.kind, "organization");
        assert_eq!(request.id, actor_id.to_string());
        app.world_mut().trigger(OrganizerArchiveRequested {
            target: OrganizerArchiveTarget::Browse,
        });
        assert_eq!(
            *app.world().resource::<DossierPageView>(),
            DossierPageView::Card
        );
        assert!(app.world().resource::<ActiveCountyDossier>().0.is_none());
    }

    #[test]
    fn keyboard_archive_chip_opens_the_exact_current_link() {
        let (mut app, entity, request) = chip_app();
        assert!(
            app.world()
                .get::<ObserverFocusTarget>(entity)
                .expect("the fixture world holds the addressed component")
                .available
        );
        app.world_mut().trigger(ObserverKeyboardActivate {
            entity,
            context: request.scope.observer.clone(),
        });
        assert_eq!(
            *app.world().resource::<DossierPageView>(),
            DossierPageView::Card
        );
        app.update();
        assert_eq!(
            *app.world().resource::<DossierPageView>(),
            DossierPageView::Subject(Box::new(request))
        );
        assert!(app.world().resource::<ActiveCountyDossier>().0.is_none());
        assert_eq!(app.world().resource::<ObserverSession>().viewed_tick, 1);
    }

    #[test]
    fn a_keyboard_activated_chip_acts_only_where_the_world_is_live() {
        for position in support::positions() {
            let (mut app, entity, request) = chip_app();
            support::put_at_keeping_place(&mut app, position);
            app.world_mut().trigger(ObserverKeyboardActivate {
                entity,
                context: request.scope.observer.clone(),
            });
            app.update();
            let live = position.world_live();
            assert_eq!(
                matches!(
                    app.world().resource::<DossierPageView>(),
                    DossierPageView::Subject(_)
                ),
                live,
                "the chip opened its page at {position:?}"
            );
            assert_eq!(
                app.world().resource::<ObserverFeedback>().message.is_some(),
                !live,
                "the refusal at {position:?}"
            );
        }
    }

    #[test]
    fn a_queued_page_request_is_applied_only_where_the_world_is_live() {
        for position in support::positions() {
            let (mut app, entity, _) = chip_app();
            let control = app
                .world()
                .get::<PlaceChipNode>(entity)
                .expect("the chip carries its control")
                .control
                .clone();
            support::put_at_keeping_place(&mut app, position);
            app.world_mut().write_message(control);
            app.update();
            assert_eq!(
                matches!(
                    app.world().resource::<DossierPageView>(),
                    DossierPageView::Subject(_)
                ),
                position.world_live(),
                "the queued request at {position:?}"
            );
        }
    }

    #[test]
    fn a_chip_is_admitted_to_focus_only_where_the_world_is_live() {
        for position in support::positions() {
            let (mut app, entity, _) = chip_app();
            support::put_at_keeping_place(&mut app, position);
            app.update();
            app.update();
            assert_eq!(
                app.world()
                    .get::<ObserverFocusTarget>(entity)
                    .expect("the chip carries a focus target")
                    .available,
                position.world_live(),
                "the focus admission at {position:?}"
            );
        }
    }

    #[test]
    fn the_card_shows_only_where_the_world_is_live() {
        for position in support::positions() {
            let (mut app, _font) = subject_card_app();
            app.finish();
            app.cleanup();
            app.update();
            app.update();
            support::put_at_keeping_place(&mut app, position);
            app.update();
            app.update();
            let world = app.world_mut();
            let shown = world
                .query_filtered::<&Visibility, With<DossierCardRoot>>()
                .single(world)
                .expect("the fixture holds exactly one card")
                == Visibility::Visible;
            assert_eq!(shown, position.world_live(), "the card at {position:?}");
        }
    }

    #[test]
    fn the_decision_return_shows_only_where_the_world_is_live() {
        use bevy::ecs::system::RunSystemOnce;
        for position in support::positions() {
            let (mut app, _, _) = chip_app();
            let campaign = app.world().resource::<ObserverSession>().campaign;
            app.world_mut()
                .resource_mut::<ObserverSession>()
                .organizer_enabled = true;
            app.insert_resource(OrganizerArchiveOrigin(Some(campaign)))
                .add_message::<ObserverCommand>()
                .add_systems(Update, sync_organizer_return);
            app.world_mut()
                .run_system_once(spawn_dossier_card)
                .expect("the Bevy system completes one run");
            let navigation = app
                .world_mut()
                .query_filtered::<Entity, With<OrganizerArchiveReturn>>()
                .single(app.world())
                .expect("the fixture holds exactly one matching row");
            support::put_at_keeping_place(&mut app, position);
            app.update();
            assert_eq!(
                app.world()
                    .get::<Node>(navigation)
                    .expect("the return control is a node")
                    .display
                    == Display::Flex,
                position.world_live(),
                "the decision return at {position:?}"
            );
        }
    }

    #[test]
    fn queued_archive_links_refuse_changed_campaign_county_generation_perspective_and_hash() {
        for mutation in 0..6 {
            let (mut app, entity, request) = chip_app();
            app.world_mut().trigger(ObserverKeyboardActivate {
                entity,
                context: request.scope.observer.clone(),
            });
            match mutation {
                0 => {
                    app.world_mut().resource_mut::<DossierCampaignId>().0 =
                        CampaignId::from_uuid(Uuid::from_u128(9));
                }
                1 => app.world_mut().resource_mut::<SelectedCounty>().0 = None,
                2 => app.world_mut().resource_mut::<DossierRefresh>().bump(),
                3 => app
                    .world_mut()
                    .resource_mut::<ObserverSession>()
                    .set_perspective(Perspective::PlayerKnowledge),
                4 => {
                    page_mut(
                        app.world_mut()
                            .resource_mut::<ActiveCountyDossier>()
                            .0
                            .as_mut()
                            .expect("the fixture set the optional field before this borrow"),
                    )
                    .links[0]
                        .target_state = ArchiveLinkedPageState::Unknown;
                }
                5 => {
                    app.world_mut()
                        .resource_mut::<ObserverFrame>()
                        .0
                        .as_mut()
                        .expect("the fixture set the optional field before this borrow")
                        .tick_content_hash = Some("b".repeat(64));
                }
                _ => unreachable!(),
            }
            app.update();
            assert_eq!(
                *app.world().resource::<DossierPageView>(),
                DossierPageView::Card,
                "scope mutation {mutation}"
            );
            assert!(app.world().resource::<ObserverFeedback>().message.is_some());
            assert!(
                !app.world()
                    .get::<ObserverFocusTarget>(entity)
                    .expect("the fixture world holds the addressed component")
                    .available
            );
        }
    }

    #[test]
    fn archive_chip_rejects_forged_activation_context_and_idle_focus_does_not_change() {
        #[derive(Resource, Default)]
        struct ChangedTargets(usize);
        let (mut app, entity, request) = chip_app();
        app.init_resource::<ChangedTargets>().add_systems(
            PostUpdate,
            |changed: Query<(), Changed<ObserverFocusTarget>>,
             mut count: ResMut<ChangedTargets>| {
                count.0 = changed.iter().count();
            },
        );
        app.update();
        app.update();
        assert_eq!(app.world().resource::<ChangedTargets>().0, 0);
        let mut wrong = request
            .scope
            .observer
            .expect("the fixture request carries its observer identity");
        wrong.tick += 1;
        app.world_mut().trigger(ObserverKeyboardActivate {
            entity,
            context: Some(wrong),
        });
        app.update();
        assert_eq!(
            *app.world().resource::<DossierPageView>(),
            DossierPageView::Card
        );
        assert!(app.world().resource::<ObserverFeedback>().message.is_some());
    }

    #[test]
    fn back_recovers_from_a_failed_link_read_without_changing_the_period() {
        let (mut app, entity, request) = chip_app();
        app.world_mut().trigger(ObserverKeyboardActivate {
            entity,
            context: request.scope.observer.clone(),
        });
        app.update();
        assert!(app.world().resource::<ActiveCountyDossier>().0.is_none());
        let mut scope = request.scope.clone();
        scope.subject = request
            .target()
            .expect("the fixture call `target` succeeds for the authored inputs");
        *app.world_mut().resource_mut::<DossierFetchState>() =
            DossierFetchState::Failed(DossierFetchError::ReadFailed("offline".into()));
        app.world_mut().write_message(DossierControl::Back(scope));
        app.update();
        assert_eq!(
            *app.world().resource::<DossierPageView>(),
            DossierPageView::Card
        );
        assert_eq!(app.world().resource::<ObserverSession>().viewed_tick, 1);
        assert!(app.world().resource::<ActiveCountyDossier>().0.is_none());
    }

    #[test]
    fn decision_return_survives_failed_and_historical_reads_but_not_a_different_origin() {
        use bevy::ecs::system::RunSystemOnce;
        let (mut app, _, _) = chip_app();
        let campaign = app.world().resource::<ObserverSession>().campaign;
        app.world_mut()
            .resource_mut::<ObserverSession>()
            .organizer_enabled = true;
        app.insert_resource(OrganizerArchiveOrigin(Some(campaign)))
            .add_message::<ObserverCommand>()
            .add_systems(Update, sync_organizer_return);
        app.world_mut()
            .run_system_once(spawn_dossier_card)
            .expect("the Bevy system completes one run");
        let navigation = app
            .world_mut()
            .query_filtered::<Entity, With<OrganizerArchiveReturn>>()
            .single(app.world())
            .expect("the fixture holds exactly one matching row");
        *app.world_mut().resource_mut::<DossierFetchState>() =
            DossierFetchState::Failed(DossierFetchError::ReadFailed("offline".into()));
        app.world_mut()
            .resource_mut::<ObserverSession>()
            .inspect_tick(0);
        app.update();
        assert_eq!(
            app.world()
                .get::<Node>(navigation)
                .expect("the fixture world holds the addressed component")
                .display,
            Display::Flex
        );
        assert_eq!(app.world().resource::<ObserverSession>().viewed_tick, 0);
        assert_eq!(app.world().resource::<ObserverSession>().durable_tick, 1);
        assert_eq!(
            *app.world().resource::<DossierPageView>(),
            DossierPageView::Card
        );

        app.world_mut().write_message(ObserverCommand::Archive);
        app.update();
        assert_eq!(
            app.world()
                .get::<Node>(navigation)
                .expect("the fixture world holds the addressed component")
                .display,
            Display::None
        );
        assert!(app.world().resource::<OrganizerArchiveOrigin>().0.is_none());

        app.world_mut().resource_mut::<OrganizerArchiveOrigin>().0 = Some(campaign);
        app.world_mut().resource_mut::<ObserverSession>().campaign =
            CampaignId::from_uuid(Uuid::from_u128(2));
        app.update();
        assert!(app.world().resource::<OrganizerArchiveOrigin>().0.is_none());
        assert_eq!(
            app.world()
                .get::<Node>(navigation)
                .expect("the fixture world holds the addressed component")
                .display,
            Display::None
        );
    }

    #[test]
    fn empty_sections_disappear_and_evidence_disclosure_keeps_original_records() {
        use bevy::ecs::system::RunSystemOnce;
        let (mut app, _, _) = chip_app();
        page_mut(
            app.world_mut()
                .resource_mut::<ActiveCountyDossier>()
                .0
                .as_mut()
                .expect("the fixture set the optional field before this borrow"),
        )
        .links
        .clear();
        app.world_mut()
            .run_system_once(spawn_dossier_card)
            .expect("the Bevy system completes one run");
        app.add_systems(Update, repaint_dossier_card.after(apply_page_requests));
        app.update();
        for (_, node) in app
            .world_mut()
            .query::<(&DossierSection, &Node)>()
            .iter(app.world())
        {
            assert_eq!(node.display, Display::None);
        }
        app.world_mut()
            .resource_mut::<DossierPresentation>()
            .details_open = true;
        app.update();
        for (section, node) in app
            .world_mut()
            .query::<(&DossierSection, &Node)>()
            .iter(app.world())
        {
            assert_eq!(
                node.display,
                if section.0 == DossierZone::Chronicle {
                    Display::Flex
                } else {
                    Display::None
                }
            );
        }
        assert!(!app
            .world_mut()
            .query::<&TextSpan>()
            .iter(app.world())
            .any(|span| span.0.contains("Exact retained narrative")));
        let scope = app
            .world()
            .resource::<ActiveCountyDossier>()
            .0
            .as_ref()
            .expect("admitted page")
            .scope
            .clone();
        app.world_mut()
            .write_message(DossierControl::Technical(scope));
        app.update();
        assert!(app
            .world_mut()
            .query::<&TextSpan>()
            .iter(app.world())
            .any(|span| span.0.contains("Exact retained narrative")));
    }

    #[test]
    fn disclosed_unlabeled_link_uses_only_its_public_identity() {
        let (mut app, entity, request) = chip_app();
        let mut unlabeled = request;
        unlabeled.label = None;
        page_mut(
            app.world_mut()
                .resource_mut::<ActiveCountyDossier>()
                .0
                .as_mut()
                .expect("the fixture set the optional field before this borrow"),
        )
        .links[0]
            .retained_label = None;
        app.world_mut()
            .get_mut::<PlaceChipNode>(entity)
            .expect("the fixture world holds the addressed component")
            .control = DossierControl::Link(unlabeled.clone());
        app.world_mut().trigger(ObserverKeyboardActivate {
            entity,
            context: unlabeled.scope.observer.clone(),
        });
        app.update();
        assert_eq!(
            *app.world().resource::<DossierPageView>(),
            DossierPageView::Subject(Box::new(unlabeled))
        );
    }

    #[test]
    fn historical_admission_uses_the_installed_period_hash_and_preserves_pending() {
        let mut session = ObserverSession::new(CampaignId::from_uuid(Uuid::nil()));
        session.ready(2, Some("b".repeat(64)));
        session.inspect_tick(1);
        assert!(session.installed(&session.context()));
        let frame = frame(&session, &"a".repeat(64));
        let mut active = ActiveCountyDossier(Some(installed(&session, &"a".repeat(64))));
        let page = dossier::retained_page(
            &active
                .0
                .as_ref()
                .expect("the fixture set the optional field before this read")
                .read,
        )
        .expect("the fixture call `retained_page` succeeds for the authored inputs")
        .clone();
        active
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .read
            .state = ArchiveDossierState::Pending {
            page: Some(page),
            reason: ArchiveDossierPending::KnowledgeRefresh,
        };
        let read = active
            .for_observer(&session, &frame, 0, "26163")
            .expect("the fixture call `for_observer` succeeds for the authored inputs");
        assert_eq!(read.scope.tick_content_hash(), Some([0xaa; 32]));
        assert_eq!(
            dossier::verified_tick(read),
            None,
            "global progress cannot verify a pending historical page"
        );
        for (refresh, county) in [(1, "26163"), (0, "26099")] {
            assert!(active
                .for_observer(&session, &frame, refresh, county)
                .is_none());
        }
        active
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .read
            .scope = ArchiveReadScope::committed(session.campaign, 1, [0xbb; 32])
            .expect("the fixture observation carries the committed value");
        assert!(active.for_observer(&session, &frame, 0, "26163").is_none());
    }

    #[test]
    fn unknown_and_unavailable_links_never_dispatch_a_guessed_subject() {
        for state in [
            ArchiveLinkedPageState::Unknown,
            ArchiveLinkedPageState::KnownUnavailable,
        ] {
            let (mut app, entity, request) = chip_app();
            page_mut(
                app.world_mut()
                    .resource_mut::<ActiveCountyDossier>()
                    .0
                    .as_mut()
                    .expect("the fixture set the optional field before this borrow"),
            )
            .links[0]
                .target_state = state;
            app.world_mut().trigger(ObserverKeyboardActivate {
                entity,
                context: request.scope.observer,
            });
            app.update();
            assert_eq!(
                *app.world().resource::<DossierPageView>(),
                DossierPageView::Card
            );
        }
    }

    #[test]
    fn repainted_archive_title_reenters_tab_order_without_recreated_link_chips() {
        use crate::observer_focus::{ObserverFocusPlugin, ObserverFocusPolicy};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::input::InputPlugin;
        use bevy::input_focus::tab_navigation::TabIndex;
        let (mut app, chip, _) = chip_app();
        app.world_mut().despawn(chip);
        page_mut(
            app.world_mut()
                .resource_mut::<ActiveCountyDossier>()
                .0
                .as_mut()
                .expect("the fixture set the optional field before this borrow"),
        )
        .links
        .clear();
        app.add_plugins((InputPlugin, ObserverFocusPlugin))
            .configure_sets(
                PreUpdate,
                ObserverFocusSystems::Registration.after(focus_eligibility),
            )
            .add_systems(Update, repaint_dossier_card.after(apply_page_requests));
        app.world_mut()
            .spawn((Window::default(), bevy::window::PrimaryWindow));
        let context = app.world().resource::<ObserverSession>().context();
        app.world_mut()
            .resource_mut::<ObserverFocusPolicy>()
            .context = Some(context.clone());
        app.world_mut()
            .run_system_once(spawn_dossier_card)
            .expect("the Bevy system completes one run");
        app.update();
        app.update();
        let title = {
            let world = app.world_mut();
            world
                .query::<(Entity, &DossierZone)>()
                .iter(world)
                .find_map(|(entity, zone)| (*zone == DossierZone::Title).then_some(entity))
                .expect("the fixture yields the searched value")
        };
        assert!(app.world().get::<TabIndex>(title).is_some());
        let (frame, mut next) = {
            let mut session = app.world_mut().resource_mut::<ObserverSession>();
            session.ready(2, Some("b".repeat(64)));
            let context = session.context();
            assert!(session.installed(&context));
            (
                frame(&session, &"b".repeat(64)),
                installed(&session, &"b".repeat(64)),
            )
        };
        page_mut(&mut next).links.clear();
        app.world_mut().insert_resource(frame);
        app.world_mut()
            .insert_resource(ActiveCountyDossier(Some(next)));
        let context = app.world().resource::<ObserverSession>().context();
        app.world_mut()
            .resource_mut::<ObserverFocusPolicy>()
            .context = Some(context.clone());
        app.update();
        assert!(app.world().get::<TabIndex>(title).is_none());
        app.update();
        let target = app
            .world()
            .get::<ObserverFocusTarget>(title)
            .expect("the fixture world holds the addressed component");
        assert_eq!(target.context.as_ref(), Some(&context));
        assert!(target.available);
        assert!(app.world().get::<TabIndex>(title).is_some());
    }

    pub(crate) fn evidence_route_app() -> (App, Entity) {
        use bevy::ecs::system::RunSystemOnce;
        let (mut app, link, _) = chip_app();
        let zone = app
            .world()
            .get::<ChildOf>(link)
            .expect("chip parent")
            .parent();
        let scope = app
            .world()
            .resource::<ActiveCountyDossier>()
            .0
            .as_ref()
            .expect("installed page")
            .scope
            .clone();
        let context = app.world().resource::<ObserverSession>().context();
        app.insert_resource(ObserverFocusPolicy {
            context: Some(context),
            modal: None,
        })
        .init_resource::<ArchiveEvidenceReceipt>()
        .add_message::<OpenArchiveEvidence>()
        .add_systems(
            Update,
            open_archive_evidence
                .after(ObserverSet::Install)
                .before(apply_page_requests),
        );
        app.world_mut()
            .run_system_once(move |mut commands: Commands| {
                spawn_control(
                    &mut commands,
                    zone,
                    "Evidence and changes".into(),
                    DossierControl::Details(scope.clone()),
                );
            })
            .expect("spawn evidence control");
        app.update();
        (app, zone)
    }

    #[test]
    fn private_evidence_request_routes_and_refuses_unavailable_controls() {
        use bevy::ecs::system::RunSystemOnce;
        let (mut app, _) = evidence_route_app();
        app.world_mut().write_message(OpenArchiveEvidence(1));
        app.update();
        assert_eq!(
            app.world().resource::<ArchiveEvidenceReceipt>().result(1),
            Some(Ok(()))
        );
        assert!(app.world().resource::<DossierPresentation>().details_open);
        app.world_mut().write_message(OpenArchiveEvidence(2));
        app.update();
        assert_eq!(
            app.world().resource::<ArchiveEvidenceReceipt>().result(2),
            Some(Err("control_stale_or_unavailable"))
        );
        assert!(app.world().resource::<DossierPresentation>().details_open);

        for scenario in ["hidden", "stale", "ambiguous", "absent", "clipped"] {
            let (mut app, zone) = evidence_route_app();
            match scenario {
                "hidden" => {
                    app.world_mut().get_mut::<Node>(zone).expect("zone").display = Display::None;
                }
                "stale" => app.world_mut().resource_mut::<DossierRefresh>().0 += 1,
                "ambiguous" => {
                    let scope = app
                        .world()
                        .resource::<ActiveCountyDossier>()
                        .0
                        .as_ref()
                        .expect("page")
                        .scope
                        .clone();
                    app.world_mut()
                        .run_system_once(move |mut commands: Commands| {
                            spawn_control(
                                &mut commands,
                                zone,
                                "Duplicate".into(),
                                DossierControl::Details(scope.clone()),
                            );
                        })
                        .expect("spawn duplicate");
                    app.update();
                }
                "absent" | "clipped" => {
                    let entity = app
                        .world_mut()
                        .query::<(Entity, &PlaceChipNode)>()
                        .iter(app.world())
                        .find_map(|(entity, chip)| {
                            matches!(chip.control, DossierControl::Details(_)).then_some(entity)
                        })
                        .expect("details");
                    if scenario == "absent" {
                        app.world_mut().despawn(entity);
                    } else {
                        app.world_mut()
                            .entity_mut(entity)
                            .insert(CalculatedClip::FullyClipped);
                    }
                }
                _ => unreachable!(),
            }
            app.world_mut().write_message(OpenArchiveEvidence(3));
            app.update();
            assert_eq!(
                app.world().resource::<ArchiveEvidenceReceipt>().result(3),
                Some(Err("control_stale_or_unavailable")),
                "{scenario}"
            );
            assert!(
                !app.world().resource::<DossierPresentation>().details_open,
                "{scenario}"
            );
        }
    }

    pub(crate) fn evidence_control(app: &mut App) -> (Entity, Option<ObservationContext>) {
        app.world_mut()
            .query::<(Entity, &PlaceChipNode)>()
            .iter(app.world())
            .find_map(|(entity, chip)| match &chip.control {
                DossierControl::Details(scope) => Some((entity, scope.observer.clone())),
                _ => None,
            })
            .expect("fixture has one evidence control")
    }

    #[test]
    fn private_open_refuses_queued_ordinary_open_without_closing() {
        let (mut app, _) = evidence_route_app();
        let durable_tick = app.world().resource::<ObserverSession>().durable_tick;
        let (entity, context) = evidence_control(&mut app);
        let selected = app.world().resource::<SelectedCounty>().0;
        let session = app.world().resource::<ObserverSession>().context();
        let installed = app.world().resource::<ActiveCountyDossier>().clone();
        app.world_mut()
            .trigger(ObserverKeyboardActivate { entity, context });
        app.world_mut().write_message(OpenArchiveEvidence(10));
        app.update();
        assert!(
            app.world().resource::<DossierPresentation>().details_open,
            "the private request must not close a disclosure opened ahead of it"
        );
        assert_eq!(
            app.world().resource::<ArchiveEvidenceReceipt>().result(10),
            Some(Err("ordinary_handler_refused"))
        );
        assert_eq!(app.world().resource::<SelectedCounty>().0, selected);
        assert_eq!(app.world().resource::<ObserverSession>().context(), session);
        assert_eq!(*app.world().resource::<ActiveCountyDossier>(), installed);
        assert_eq!(
            app.world().resource::<ObserverSession>().durable_tick,
            durable_tick
        );
    }

    #[test]
    fn private_open_receipt_survives_a_later_ordinary_close() {
        let (mut app, _) = evidence_route_app();
        let (entity, context) = evidence_control(&mut app);
        app.add_systems(
            Update,
            (move |mut commands: Commands| {
                commands.trigger(ObserverKeyboardActivate {
                    entity,
                    context: context.clone(),
                });
            })
            .after(open_archive_evidence)
            .before(apply_page_requests),
        );
        app.world_mut().write_message(OpenArchiveEvidence(11));
        app.update();
        assert!(
            !app.world().resource::<DossierPresentation>().details_open,
            "the later ordinary activation retains toggle semantics"
        );
        assert_eq!(
            app.world().resource::<ArchiveEvidenceReceipt>().result(11),
            Some(Ok(())),
            "the private open succeeded before the ordinary close"
        );
    }

    #[test]
    fn private_open_refuses_scope_changed_before_handler_consumption() {
        let (mut app, _) = evidence_route_app();
        let durable_tick = app.world().resource::<ObserverSession>().durable_tick;
        let selected = app.world().resource::<SelectedCounty>().0;
        let session = app.world().resource::<ObserverSession>().context();
        let installed = app.world().resource::<ActiveCountyDossier>().clone();
        app.add_systems(
            Update,
            (|mut refresh: ResMut<DossierRefresh>| {
                refresh.0 += 1;
            })
            .after(open_archive_evidence)
            .before(apply_page_requests),
        );
        app.world_mut().write_message(OpenArchiveEvidence(12));
        app.update();
        assert_eq!(
            app.world().resource::<ArchiveEvidenceReceipt>().result(12),
            Some(Err("ordinary_handler_refused"))
        );
        assert!(!app.world().resource::<DossierPresentation>().details_open);
        assert_eq!(app.world().resource::<SelectedCounty>().0, selected);
        assert_eq!(app.world().resource::<ObserverSession>().context(), session);
        assert_eq!(*app.world().resource::<ActiveCountyDossier>(), installed);
        assert_eq!(
            app.world().resource::<ObserverSession>().durable_tick,
            durable_tick
        );
    }

    /// The subject card with its systems, before the app starts; the app is in a live game.
    fn subject_card_app() -> (App, Handle<Font>) {
        let campaign = CampaignId::from_uuid(Uuid::nil());
        let mut session = ObserverSession::new(campaign);
        session.ready(1, Some("a".repeat(64)));
        assert!(session.installed(&session.context()));
        let frame = frame(&session, &"a".repeat(64));
        let installed = installed(&session, &"a".repeat(64));
        let view = DossierPageView::Subject(Box::new(SubjectPageRequest {
            scope: installed.scope.clone(),
            kind: "county".into(),
            id: "26163".into(),
            label: Some("Wayne County".into()),
        }));
        let atlas = CountyAtlas::parse(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/map/county_atlas.bin"
        )))
        .expect("fixture atlas");
        let selected = SelectedCounty(atlas.index_of_fips("26163"));
        let (mut app, font) = crate::test_support::ui_text_app();
        app.insert_resource(atlas)
            .insert_resource(selected)
            .insert_resource(session)
            .insert_resource(frame)
            .insert_resource(DossierCampaignId(campaign))
            .init_resource::<ObserverUiState>()
            .insert_resource(ActiveCountyDossier(Some(installed)))
            .insert_resource(view)
            .init_resource::<DossierRefresh>()
            .init_resource::<DossierFetchState>()
            .init_resource::<DossierPresentation>()
            .add_systems(Startup, spawn_dossier_card)
            .add_systems(Update, (repaint_dossier_card, polish_observer_card).chain());
        support::place_at(
            &mut app,
            NavigationSnapshot::in_game_at(Place::Map(MapRail::Dossier)),
        );
        (app, font)
    }

    #[test]
    fn archive_control_labels_have_real_font_layout_in_card() {
        let (mut app, font) = subject_card_app();
        app.finish();
        app.cleanup();
        app.update();
        for mut text_font in app
            .world_mut()
            .query::<&mut TextFont>()
            .iter_mut(app.world_mut())
        {
            text_font.font = font.clone().into();
        }
        for _ in 0..4 {
            app.update();
        }
        let world = app.world_mut();
        let controls: Vec<_> = world
            .query::<(&PlaceChipNode, &Children, &ComputedNode)>()
            .iter(world)
            .filter_map(|(chip, children, node)| {
                let label = match &chip.control {
                    DossierControl::Back(_) => "Back to county",
                    DossierControl::Details(_) => "Evidence and changes",
                    _ => return None,
                };
                Some((label, children[0], node.size()))
            })
            .collect();
        assert_eq!(controls.len(), 2);
        for (label, child, parent_size) in controls {
            assert_eq!(world.get::<Text>(child).expect("control label").0, label);
            let size = world
                .get::<ComputedNode>(child)
                .expect("label layout")
                .size();
            assert!(
                size.is_finite() && size.x > 0.0 && size.y > 0.0,
                "{label}: {size:?}"
            );
            assert!(
                size.x <= parent_size.x,
                "{label}: {size:?} in {parent_size:?}"
            );
        }
    }

    #[test]
    fn pending_evidence_expansion_explicitly_waits_instead_of_claiming_empty_history() {
        let mut session = ObserverSession::new(CampaignId::from_uuid(Uuid::nil()));
        session.ready(1, Some("a".repeat(64)));
        let mut installed = installed(&session, &"a".repeat(64));
        let page = dossier::retained_page(&installed.read)
            .expect("the fixture call `retained_page` succeeds for the authored inputs")
            .clone();
        installed.read.processed_tick = 99;
        installed.read.state = ArchiveDossierState::Pending {
            page: Some(page),
            reason: ArchiveDossierPending::ReceiptProcessing,
        };
        let rows = technical_evidence_rows(&installed.read);
        assert_eq!(rows[0][0].text, "Changes await Archive completion.");
        let text: String = rows
            .iter()
            .flatten()
            .map(|segment| segment.text.as_str())
            .collect();
        assert!(!text.to_lowercase().contains("no changes"));
        assert!(text.contains("Exact retained narrative"));
    }

    #[test]
    fn archive_technical_toggle_keeps_admitted_page_and_exact_citations() {
        let (mut app, _) = evidence_route_app();
        app.world_mut().write_message(OpenArchiveEvidence(1));
        app.update();
        let installed = app
            .world()
            .resource::<ActiveCountyDossier>()
            .0
            .as_ref()
            .expect("admitted page")
            .clone();
        assert!(!app.world().resource::<DossierPresentation>().technical_open);
        app.world_mut()
            .write_message(DossierControl::Technical(installed.scope.clone()));
        app.update();
        assert!(app.world().resource::<DossierPresentation>().technical_open);
        let retained = app
            .world()
            .resource::<ActiveCountyDossier>()
            .0
            .as_ref()
            .expect("toggle must not clear admitted page");
        assert_eq!(retained.scope, installed.scope);
        let technical: String = technical_evidence_rows(&retained.read)
            .iter()
            .flatten()
            .map(|part| part.text.as_str())
            .collect();
        assert!(
            technical.contains("Exact retained narrative") && technical.contains(&"02".repeat(32))
        );
        let citation: String =
            dossier_compose::retained_signal_segments(&signal(), SignalDetailLevel::Technical)
                .iter()
                .map(|part| part.text.as_str())
                .collect();
        assert!(citation.contains("observed-source") && citation.contains("exact/locator"));
        app.world_mut().resource_mut::<DossierRefresh>().0 += 1;
        app.world_mut()
            .write_message(DossierControl::Technical(installed.scope));
        app.update();
        assert!(
            app.world().resource::<DossierPresentation>().technical_open,
            "stale toggle rejected"
        );
    }

    #[test]
    fn ordinary_archive_evidence_keeps_readable_values_without_technical_publication() {
        let mut session = ObserverSession::new(CampaignId::from_uuid(Uuid::nil()));
        session.ready(1, Some("a".repeat(64)));
        let installed = installed(&session, &"a".repeat(64));
        let text: String = evidence_rows(&installed.read)
            .iter()
            .flatten()
            .map(|part| part.text.as_str())
            .collect();
        assert!(
            text.contains("observed at period 1"),
            "dated observation: {text}"
        );
        assert!(
            !text.contains("Content SHA256") && !text.contains("Original publication"),
            "{text}"
        );
        let text: String =
            dossier_compose::retained_signal_segments(&signal(), SignalDetailLevel::Expanded)
                .iter()
                .map(|part| part.text.as_str())
                .collect();
        assert!(text.contains("Original jobs label: 1469 annual average jobs"));
        assert!(
            !text.contains("Field:") && !text.contains("Locator:"),
            "{text}"
        );
    }

    #[test]
    fn retained_signal_labels_and_citations_are_not_reconstructed_from_atom_keys() {
        let signal = signal();
        let collapsed =
            dossier_compose::retained_signal_segments(&signal, SignalDetailLevel::Collapsed);
        assert_eq!(collapsed[0].text, "Original jobs label: ");
        assert_eq!(collapsed[1].text, "1469 annual average jobs");
        let expanded =
            dossier_compose::retained_signal_segments(&signal, SignalDetailLevel::Technical);
        assert!(expanded[2].text.contains("observed-source"));
        assert!(expanded[2].text.contains("exact/locator"));
    }

    #[test]
    fn rendered_signal_rows_stack_and_wrap_without_losing_citation_bytes() {
        let rows = vec![dossier_compose::retained_signal_segments(
            &signal(),
            SignalDetailLevel::Technical,
        )];
        let expected: String = rows[0].iter().map(|part| part.text.as_str()).collect();
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
        ))
        .add_systems(Startup, move |mut commands: Commands| {
            let zone = commands.spawn((Text::new(""), DossierZone::Signals)).id();
            set_segment_rows(&mut commands, zone, &rows);
        });
        app.update();
        let world = app.world_mut();
        let (_, container, children) = world
            .query::<(&DossierZone, &Node, &Children)>()
            .single(world)
            .expect("the fixture holds exactly one matching row");
        assert_eq!(container.flex_direction, FlexDirection::Column);
        assert_eq!(container.width, percent(100));
        let row = children[0];
        let node = world
            .get::<Node>(row)
            .expect("the fixture world holds the addressed component");
        assert_eq!(node.min_width, px(0));
        assert_eq!(
            world
                .get::<TextLayout>(row)
                .expect("the fixture world holds the addressed component")
                .linebreak,
            LineBreak::WordOrCharacter
        );
        let actual: String = world
            .get::<Children>(row)
            .expect("the fixture world holds the addressed component")
            .iter()
            .map(|span| {
                world
                    .get::<TextSpan>(span)
                    .expect("the fixture world holds the addressed component")
                    .0
                    .as_str()
            })
            .collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn campaign_default_uses_the_runtime_default_uuid_without_env() {
        let env = EnvVarGuard::lock(CAMPAIGN_ENV);
        env.remove();
        assert_eq!(
            DossierCampaignId::default().0,
            CampaignId::from_uuid(Uuid::from_u128(DEFAULT_CAMPAIGN_UUID))
        );
    }
    #[test]
    fn campaign_default_reads_a_canonical_env_uuid() {
        let env = EnvVarGuard::lock(CAMPAIGN_ENV);
        env.set("28100000-0000-0000-0000-000000000002");
        assert_eq!(
            DossierCampaignId::default().0,
            CampaignId::from_uuid(Uuid::from_u128(0x2810_0000_0000_0000_0000_0000_0000_0002))
        );
    }
    #[test]
    fn fetch_error_display_is_honest() {
        assert_eq!(
            DossierFetchError::ReaderAbsent("missing env".into()).to_string(),
            "Archive reader not configured (missing env)"
        );
        assert!(DossierFetchError::ReadFailed("connection refused".into())
            .to_string()
            .starts_with("Archive fetch failed — "));
    }

    #[derive(Resource, Default)]
    struct WikiWayInProbe(Vec<WikiPageRequested>);

    fn probe_wiki_requests(
        mut reader: MessageReader<WikiPageRequested>,
        mut probe: ResMut<WikiWayInProbe>,
    ) {
        for request in reader.read() {
            probe.0.push(request.clone());
        }
    }

    #[test]
    fn the_subject_page_way_in_opens_the_archive_wiki_for_its_subject() {
        let campaign = CampaignId::from_uuid(Uuid::nil());
        let mut session = ObserverSession::new(campaign);
        session.ready(1, Some("a".repeat(64)));
        assert!(session.installed(&session.context()));
        let frame = frame(&session, &"a".repeat(64));
        let installed = installed(&session, &"a".repeat(64));
        let view = DossierPageView::Subject(Box::new(SubjectPageRequest {
            scope: installed.scope.clone(),
            kind: "county".into(),
            id: "26163".into(),
            label: Some("Wayne County".into()),
        }));
        let atlas = CountyAtlas::parse(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/map/county_atlas.bin"
        )))
        .expect("fixture atlas");
        let selected = SelectedCounty(atlas.index_of_fips("26163"));
        let (mut app, _font) = crate::test_support::ui_text_app();
        app.insert_resource(atlas)
            .insert_resource(selected)
            .insert_resource(session)
            .insert_resource(frame)
            .insert_resource(DossierCampaignId(campaign))
            .init_resource::<ObserverUiState>()
            .insert_resource(ActiveCountyDossier(Some(installed)))
            .insert_resource(view)
            .init_resource::<DossierRefresh>()
            .init_resource::<DossierFetchState>()
            .init_resource::<DossierPresentation>()
            .init_resource::<WikiWayInProbe>()
            .add_message::<WikiPageRequested>()
            .add_observer(wiki_way_in_activate)
            .add_systems(Startup, spawn_dossier_card)
            .add_systems(PreUpdate, focus_eligibility)
            .add_systems(Update, probe_wiki_requests)
            .add_systems(Update, (repaint_dossier_card, polish_observer_card).chain());
        support::place_at(
            &mut app,
            NavigationSnapshot::in_game_at(Place::Map(MapRail::Dossier)),
        );
        app.finish();
        app.cleanup();
        app.update();
        app.update();

        let way_in: Vec<(Entity, &WikiWayInNode)> = app
            .world_mut()
            .query::<(Entity, &WikiWayInNode)>()
            .iter(app.world())
            .collect();
        assert_eq!(way_in.len(), 1, "the subject page carries one way-in");
        let (entity, node) = way_in[0];
        let focus = app
            .world()
            .get::<crate::observer_focus::ObserverFocusTarget>(entity)
            .expect("the way-in carries a focus target");
        assert!(
            focus.available,
            "the way-in is admitted into the focus tree on the subject page"
        );
        assert_eq!(
            node.request.target.subject().kind(),
            ArchiveSubjectKind::County
        );
        assert_eq!(node.request.target.subject().id(), "26163");
        assert_eq!(node.request.target.label(), Some("Wayne County"));

        app.world_mut().trigger(ObserverKeyboardActivate {
            entity,
            context: None,
        });
        app.update();
        let probe = app.world().resource::<WikiWayInProbe>();
        assert_eq!(probe.0.len(), 1, "activation opens one wiki page request");
        assert_eq!(
            probe.0[0].target.subject().kind(),
            ArchiveSubjectKind::County
        );
        assert_eq!(probe.0[0].target.subject().id(), "26163");
        assert_eq!(probe.0[0].target.label(), Some("Wayne County"));
    }
}
