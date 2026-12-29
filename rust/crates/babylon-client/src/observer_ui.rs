//! Native observer shell. All economic readings come from one installed frame.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use babylon_interface::theme::ColorToken;
use babylon_persistence::observer_reader::ObserverEconomySnapshot;
use bevy::ecs::system::SystemParam;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::atlas::CountyAtlas;
use crate::campaign_browser::ComparisonPanel;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::map::CountyMapScope;
use crate::map::{HoveredCounty, SelectedCounty, UsState};
use crate::map_economy_lens::MapLensProjection;
use crate::map_economy_lens::WorkforceMetric;
use crate::map_economy_lens::{
    CountyLensReading, EconomyMetric, MapLens, MaterialLensKind, ScopeTransition,
};
use crate::map_soil;
use crate::navigation::{
    MapLevel, Navigation, NavigationSnapshot, Overlay, Place, Popover, PopoverKind, Screen,
    TitleMenu, Workspace,
};
use crate::observer::ObserverSession;
use crate::observer::Perspective;
use crate::observer_controls;
use crate::observer_controls::ControlAvailability;
use crate::observer_focus::{
    ObserverFocusPolicy, ObserverFocusSystems, ObserverFocusTarget, ObserverKeyboardActivate,
    ObserverKeyboardClaim,
};
use crate::observer_layout::{HistoryDrawerState, ObserverLayout, ObserverRegion};
use crate::observer_opening::ProductionRoot;
use crate::observer_progress::OperationProgress;
use crate::observer_theme as theme;
use crate::observer_warning::ObserverWarningRoot;
use crate::organizer::interface_tour::TourRoot;
use crate::organizer::ui::OrganizerAction;
use crate::organizer::ui::OrganizerInspectorRoot;
use crate::organizer::OrganizerClient;
use crate::organizer::OrganizerInspector;
use crate::organizer::OrganizerSceneRegion;
use crate::production::ProductionCommand;
use crate::ui;
use crate::ui::dossier_card::{ActiveCountyDossier, DossierFetchState, DossierRefresh};
use crate::ui::{Block, Interaction, Stand};
use crate::visit_history::position::NavigationFocus;
use crate::visit_history::position::ReadingRegion;
use crate::visual_assets::ObserverFonts;
use babylon_persistence::observer_reader::ObserverVisibility;
use babylon_persistence::production_observation::ProductionSnapshot;
use babylon_persistence::ProductionEvidenceDigest;
use babylon_persistence::ProductionEvidenceError;
use bevy::camera::visibility::RenderLayers;
use bevy::input::mouse::MouseScrollUnit;
use bevy::input::mouse::MouseWheel;
use bevy::picking::hover::HoverMap;
use bevy::text::LineBreak;
use bevy::ui::UiSystems;

#[path = "holding.rs"]
mod holding;
#[path = "map_trail.rs"]
mod trail;

pub(crate) const OBSERVER_PANEL_BOTTOM: f32 = 56.0;

pub(crate) type ProductionEvidenceOutcome =
    Result<Option<ProductionEvidenceDigest>, ProductionEvidenceError>;

#[derive(Resource, Default)]
pub struct ObserverFrame(
    pub Option<ObserverEconomySnapshot>,
    pub(crate) Option<ProductionEvidenceOutcome>,
);

impl ObserverFrame {
    /// Returns only the exact installed period and capability for this session.
    /// Async generation is checked before installation by the IO task.
    #[must_use]
    pub fn for_session(&self, session: &ObserverSession) -> Option<&ObserverEconomySnapshot> {
        self.0.as_ref().filter(|frame| {
            frame.campaign_id == session.campaign.as_uuid().to_string()
                && frame.resolve_tick == session.viewed_tick
                && matches!(
                    (session.context().perspective, frame.visibility),
                    (Perspective::FullObserver, ObserverVisibility::FullObserver)
                        | (
                            Perspective::PlayerKnowledge,
                            ObserverVisibility::KnownPreview
                        )
                )
                && session
                    .foundation_digest
                    .as_ref()
                    .is_none_or(|digest| *digest == frame.foundation_digest)
                && (session.viewed_tick != session.durable_tick
                    || frame.tick_content_hash == session.content_hash)
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoadLayer {
    #[default]
    EconomyNetwork,
    SelectedPaths,
    CapturedRoads,
}

/// Industry filters affect presentation only; neighboring supplier/buyer endpoints stay visible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum NetworkSector {
    #[default]
    All,
    Agriculture,
    Mining,
    Manufacturing,
    Production,
    Maintenance,
    Wholesale,
    Retail,
    EndBuyers,
}
impl NetworkSector {
    pub const GROUPS: [Self; 8] = [
        Self::Agriculture,
        Self::Mining,
        Self::Manufacturing,
        Self::Production,
        Self::Maintenance,
        Self::Wholesale,
        Self::Retail,
        Self::EndBuyers,
    ];
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All industries",
            Self::Agriculture => "Agriculture / forestry",
            Self::Mining => "Extraction",
            Self::Manufacturing => "Manufacturing",
            Self::Production => "Commodity / service producers",
            Self::Maintenance => "Maintenance",
            Self::Wholesale => "Wholesale",
            Self::Retail => "Retail",
            Self::EndBuyers => "End buyers",
        }
    }
}

// These are independent presentation preferences and disclosures, not transport phases.
#[allow(
    clippy::struct_excessive_bools,
    reason = "the struct mirrors the authored flag schema"
)]
#[derive(Resource)]
pub struct ObserverUiState {
    pub lens: MapLens,
    pub road_layer: RoadLayer,
    pub network_sector: NetworkSector,
    pub reduced_motion: bool,
    pub larger_interface: bool,
    pub stop_on_delivery: bool,
    pub evidence_open: bool,
    pub economic_details_open: bool,
}
impl Default for ObserverUiState {
    fn default() -> Self {
        Self {
            lens: MapLens::Relationships,
            road_layer: RoadLayer::default(),
            network_sector: NetworkSector::default(),
            reduced_motion: false,
            larger_interface: false,
            stop_on_delivery: false,
            evidence_open: false,
            economic_details_open: false,
        }
    }
}

#[derive(Resource, Default)]
pub struct ObserverViewport(pub Option<Rect>);

/// Short, non-sensitive explanations for declined controls.
#[derive(Resource, Default)]
pub(crate) struct ObserverFeedback {
    pub message: Option<&'static str>,
    pub revision: u64,
    pub expires_at: f64,
}
impl ObserverFeedback {
    pub(crate) fn reject(&mut self, reason: &'static str, now: f64) {
        self.show(reason, now, 4.0);
    }

    /// Say what happened without the player's doing. It stays longer than an answer to a press, because the player
    /// may be looking elsewhere.
    pub(crate) fn tell(&mut self, news: &'static str, now: f64) {
        self.show(news, now, 20.0);
    }

    fn show(&mut self, message: &'static str, now: f64, seconds: f64) {
        self.message = Some(message);
        self.revision = self.revision.wrapping_add(1);
        self.expires_at = now + seconds;
    }
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObserverCommand {
    TogglePlay,
    Step,
    /// Record the choice to play on past a finite campaign's verdict period (ADR370).
    KeepPlaying,
    Speed,
    Perspective,
    PreviousPeriod,
    NextPeriod,
    Live,
    Lens(EconomyMetric),
    Workforce(WorkforceMetric),
    MaterialLens(MaterialLensKind),
    CycleGood(bool),
    Archive,
    Menu,
    ObserverCampaigns,
    NewCampaign,
    NewOrganizerCampaign,
    NewNationalCampaign,
    NewNationalEconomyCampaign,
    NewDelayedCampaign,
    NewSharedFreightAmpleCampaign,
    NewSharedFreightConstrainedCampaign,
    NewStatewideBaselineCampaign,
    NewStatewideFreightConstraintCampaign,
    NewStatewidePackagingShortageCampaign,
    NewStatewideBothCampaign,
    NewStatewideMaintenanceBaselineCampaign,
    NewStatewideMaintenanceLaborShortageCampaign,
    NewStatewideMaintenancePartsShortageCampaign,
    NewStatewideMaintenanceBothCampaign,

    ReopenCampaign,
    Quit,
    UiScale,
    ReducedMotion,
    MusicVolume,
    EffectsVolume,
    MusicTrack,
    History,
    StopOnDelivery,
    Disclosure(PopoverKind),
    Evidence,
    EconomicDetails,
    Money,
    Relationships,
    /// Choose the agitation readiness lens of the World map.
    Readiness,
    /// Color the World map by the soil its farms have lost (ADR440).
    Soil,
    RoadLayer(RoadLayer),
    NetworkSector(NetworkSector),
    /// Open the class hypergraph's workspace; the Classes plugin admits it as the G key.
    Classes,
    /// Opens the money and the work of the country.
    Circulation,
    /// Opens the share market.
    Market,
    /// Open what ties the selected county to other places; the Classes plugin admits it.
    CountyWeb,
    /// Open this state on the World map.
    OpenState(UsState),
    /// Open the state of the selected county on the World map.
    OpenSelectedState,
    /// Close the state open on the World map and show the whole country.
    WholeCountry,
}

#[derive(Component, Clone, Copy)]
struct ObserverButton {
    command: ObserverCommand,
    in_menu: bool,
}

#[derive(Component)]
struct ObserverButtonCaption(ObserverCommand);
#[derive(Component)]
struct ControlDrawer(PopoverKind);
#[derive(Component)]
struct HistoryControls;
#[derive(Component)]
struct VerificationDetails;
#[derive(Component)]
struct ControlHint;

#[derive(Component)]
struct CircuitNavigation;

#[derive(Component, Clone, Copy)]
enum ObserverText {
    Clock,
    CampaignMeans,
    Identity,
    Status,
    Legend,
    County,
    Measures,
    Hover,
    Evidence,
    EvidenceDetails,
    Production,
    Developments,
    Source,
}

#[derive(Component)]
struct ObserverInspector;
#[derive(Component)]
struct EconomicReadings;
#[derive(Component)]
struct MapLensControls;
#[derive(Component)]
struct CircuitGuide;

#[derive(Component)]
pub struct ObserverMenu;
/// One of the three columns the menu spawns. The home page and the pause menu have none: the
/// title and the pause dialog draw them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuColumn {
    /// The saved games.
    SavedGames,
    /// The observer campaigns.
    Campaigns,
    /// The settings.
    Settings,
}

#[derive(Component)]
struct MenuSection(MenuColumn);
#[derive(Component)]
struct MenuHeading;
/// The saved-campaign browser occupies its own bounded menu column.
#[derive(Component)]
pub struct ObserverCampaignCatalog;

/// Full-window UI camera; the geography camera owns only the map viewport.
#[derive(Component)]
pub struct ObserverUiCamera;

/// Explicit presentation roles; the native font resource is required, not optional.
#[derive(Component, Clone, Copy)]
pub(crate) enum ObserverFontRole {
    Body,
    Display,
    Script,
    Exact,
}

/// What is printed on a block is set in the poster face, a little larger because that face is narrow.
const BLOCK_LABEL_SCALE: f32 = 1.14;

pub(crate) fn apply_fonts(
    fonts: Res<ObserverFonts>,
    mut labels: Query<
        (&ObserverFontRole, &mut TextFont, Option<&ChildOf>),
        Added<ObserverFontRole>,
    >,
    blocks: Query<(), With<Block>>,
) {
    for (role, mut font, parent) in &mut labels {
        let printed = parent.is_some_and(|parent| blocks.contains(parent.parent()));
        if printed && matches!(role, ObserverFontRole::Body) {
            font.font = FontSource::Handle(fonts.display.clone());
            font.weight = FontWeight::SEMIBOLD;
            if let FontSize::Px(size) = font.font_size {
                font.font_size = FontSize::Px((size * BLOCK_LABEL_SCALE).round());
            }
            continue;
        }
        font.font = FontSource::Handle(match role {
            ObserverFontRole::Body => fonts.body.clone(),
            ObserverFontRole::Display => fonts.display.clone(),
            ObserverFontRole::Script => fonts.script.clone(),
            // Bevy's bundled Fira Mono remains the deliberate exact-value face.
            ObserverFontRole::Exact => Handle::default(),
        });
        if matches!(role, ObserverFontRole::Display) {
            font.weight = FontWeight::SEMIBOLD;
        }
    }
}

fn label(text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    role_label(text, size, color, ObserverFontRole::Body)
}

fn role_label(
    text: impl Into<String>,
    size: f32,
    color: Color,
    role: ObserverFontRole,
) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        TextLayout::linebreak(LineBreak::WordOrCharacter),
        role,
        DeclaredSurface::new(SurfaceId::ObserverShell),
    )
}

fn block_label(text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        label(text, size, color),
        Node {
            max_width: percent(100),
            flex_shrink: 0.0,
            ..default()
        },
    )
}

/// Preserve every identity character while bounding the inspector's line width.
fn wrapped_identity(value: &str) -> String {
    let mut wrapped = String::with_capacity(value.len() + value.len() / 24);
    for (index, character) in value.chars().enumerate() {
        if index > 0 && index % 24 == 0 {
            wrapped.push('\n');
        }
        wrapped.push(character);
    }
    wrapped
}

/// What a shell command is for, as a colour: the step that moves time on, or everything else.
const fn command_accent(command: ObserverCommand) -> ColorToken {
    if matches!(command, ObserverCommand::Step) {
        ColorToken::Gold
    } else {
        ColorToken::Chrome3
    }
}

pub(crate) fn button(parent: &mut ChildSpawnerCommands, text: &str, command: ObserverCommand) {
    scoped_button(parent, text, command, false);
}

fn scoped_button(
    parent: &mut ChildSpawnerCommands,
    text: &str,
    command: ObserverCommand,
    in_menu: bool,
) {
    parent
        .spawn((
            ui::block(command_accent(command)),
            ObserverFocusTarget::action(None),
            Node {
                width: match command {
                    ObserverCommand::TogglePlay => px(200),
                    ObserverCommand::Step => px(174),
                    _ => Val::Auto,
                },
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::axes(px(14), px(7)),
                flex_shrink: 0.0,
                min_width: px(0),
                ..default()
            },
            ObserverButton { command, in_menu },
            NavigationFocus::Observer(command),
            DeclaredSurface::new(SurfaceId::ObserverShell),
        ))
        .with_child((
            label(text, 15.0, theme::PAPER),
            ObserverButtonCaption(command),
        ))
        .insert(Name::new(if matches!(command, ObserverCommand::Step) {
            "wayne.advance"
        } else {
            "observer.action"
        }));
}

fn row() -> Node {
    Node {
        column_gap: px(8),
        align_items: AlignItems::Center,
        min_width: px(0),
        ..default()
    }
}

#[derive(Component)]
struct ObserverChrome {
    organizer: bool,
}

fn spawn_hud(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(16),
                right: px(16),
                top: px(8),
                height: px(98),
                padding: UiRect::axes(px(8), px(2)),
                flex_direction: FlexDirection::Column,
                row_gap: px(0),
                ..default()
            },
            ui::plate(),
            ZIndex(8),
            ObserverChrome { organizer: false },
            TabGroup::new(0),
            DeclaredSurface::new(SurfaceId::ObserverShell),
        ))
        .with_children(|hud| {
            hud.spawn(Node {
                width: percent(100),
                height: px(34),
                flex_shrink: 0.0,
                ..row()
            })
            .with_children(|bar| {
                crate::visit_history::spawn(bar);
                bar.spawn(role_label(
                    "BABYLON",
                    26.0,
                    theme::PAPER,
                    ObserverFontRole::Display,
                ))
                .insert((
                    crate::organizer::processing_feedback::IdleHeading,
                    Node::default(),
                ));
                bar.spawn((
                    label("Opening your game", 13.0, theme::PAPER),
                    Node {
                        width: px(160),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    crate::organizer::processing_feedback::IdleHeading,
                    ObserverText::Clock,
                    ObserverFocusTarget::reading(None),
                ));
                crate::organizer::processing_feedback::spawn(bar);
                bar.spawn(Node {
                    flex_grow: 1.0,
                    ..default()
                })
                .insert(crate::organizer::processing_feedback::IdleHeading);
                button(
                    bar,
                    "Time +",
                    ObserverCommand::Disclosure(PopoverKind::TimeControls),
                );
                bar.spawn(Node {
                    width: px(12),
                    ..default()
                });
                let circuit =
                    crate::production::button(bar, "Circuit [P]", ProductionCommand::Open);
                bar.commands().entity(circuit).insert(CircuitNavigation);
                crate::production::button(bar, "World [M]", ProductionCommand::Map);
                button(bar, crate::classes::OPEN_LABEL, ObserverCommand::Classes);
                button(
                    bar,
                    crate::circulation::OPEN_LABEL,
                    ObserverCommand::Circulation,
                );
                button(bar, "Menu [Esc]", ObserverCommand::Menu);
                button(bar, "Advance one period", ObserverCommand::Step);
            });
            hud.spawn(Node {
                width: percent(100),
                height: px(60),
                flex_shrink: 0.0,
                ..row()
            })
            .with_children(spawn_hud_readings);
        });
}

fn spawn_hud_readings(bar: &mut ChildSpawnerCommands) {
    let resources = crate::organizer::resource_hud::spawn(bar);
    bar.commands().entity(resources).insert((
        ObserverText::CampaignMeans,
        Node {
            flex_grow: 1.0,
            flex_basis: px(0),
            height: px(60),
            column_gap: px(8),
            min_width: px(0),
            ..default()
        },
    ));
    bar.spawn((
        label("", 12.0, theme::YELLOW),
        ObserverText::Status,
        // Two notices beside the pause line take four lines of this width. It starts at the row's top, so a
        // longer one runs down over the scene and never up over the buttons.
        Node {
            width: px(340),
            max_width: px(340),
            min_width: px(0),
            flex_shrink: 0.0,
            align_self: AlignSelf::FlexStart,
            ..default()
        },
    ));
    bar.spawn((label("", 13.0, theme::GRAY), ObserverText::Identity));
}

fn spawn_inspector(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::all(px(18)),
                row_gap: px(18),
                flex_direction: FlexDirection::Column,
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ObserverRegion::Context,
            ui::plate(),
            ZIndex(6),
            ObserverInspector,
            ReadingRegion::ObserverInspector,
            TabGroup::new(10),
            DeclaredSurface::new(SurfaceId::ObserverShell),
        ))
        .with_children(|panel| {
            panel.spawn((
                role_label(
                    "Select a county",
                    29.0,
                    theme::PAPER,
                    ObserverFontRole::Display,
                ),
                ObserverText::County,
            ));
            holding::spawn(panel);
            panel.spawn((
                context_column(),
                crate::observer_map3d::money_map::MoneyRail,
            ));
            panel.spawn((
                // Smaller than the counts above it, which lead the panel.
                block_label("", 15.0, theme::PAPER),
                ObserverText::Production,
                ObserverFocusTarget::reading(None),
            ));
            panel.spawn((
                context_column(),
                crate::production::ProductionCountyCohorts,
                DeclaredSurface::new(SurfaceId::ObserverProduction),
            ));
            panel.spawn((
                block_label("", 15.0, theme::GRAY),
                ObserverText::Developments,
            ));
            button(
                panel,
                "Economic readings +",
                ObserverCommand::EconomicDetails,
            );
            panel
                .spawn((context_column(), EconomicReadings))
                .with_children(|detail| {
                    detail.spawn((
                        role_label("", 14.0, theme::PAPER, ObserverFontRole::Exact),
                        ObserverText::Measures,
                        ObserverFocusTarget::reading(None),
                    ));
                    detail.spawn((block_label("", 14.0, theme::GRAY), ObserverText::Source));
                    button(
                        detail,
                        "Choose a map lens",
                        ObserverCommand::Disclosure(PopoverKind::LensPicker),
                    );
                });
            button(
                panel,
                "Read the cited Archive [I]",
                ObserverCommand::Archive,
            );
            panel.spawn((block_label("", 13.0, theme::GRAY), ObserverText::Evidence));
        });
}

pub(crate) fn context_column() -> Node {
    Node {
        width: percent(100),
        flex_shrink: 0.0,
        min_width: px(0),
        flex_direction: FlexDirection::Column,
        row_gap: px(12),
        ..default()
    }
}

fn paint_economic_readings(
    ui: Res<ObserverUiState>,
    mut sections: Query<&mut Node, With<EconomicReadings>>,
) {
    for mut node in &mut sections {
        let display = if ui.economic_details_open {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

fn spawn_footer(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::axes(px(8), px(0)),
                column_gap: px(12),
                align_items: AlignItems::Center,
                overflow: Overflow::scroll_x(),
                ..default()
            },
            BackgroundColor(theme::INK),
            ObserverChrome { organizer: false },
            ObserverRegion::Footer,
            TabGroup::new(40),
            ZIndex(8),
            DeclaredSurface::new(SurfaceId::ObserverShell),
        ))
        .with_children(|bar| {
            button(bar, "Trends [H]", ObserverCommand::History);
            bar.spawn((row(), HistoryControls))
                .with_children(|controls| {
                    button(controls, "< Period", ObserverCommand::PreviousPeriod);
                    button(controls, "Period >", ObserverCommand::NextPeriod);
                    button(controls, "Return Live", ObserverCommand::Live);
                });
            bar.spawn((row(), MapLensControls))
                .with_children(|controls| {
                    button(
                        controls,
                        "Map lens +",
                        ObserverCommand::Disclosure(PopoverKind::LensPicker),
                    );
                    button(controls, "< Commodity", ObserverCommand::CycleGood(true));
                    button(controls, "Commodity >", ObserverCommand::CycleGood(false));
                    controls.spawn((label("", 12.0, theme::PAPER), ObserverText::Legend));
                });
            bar.spawn((
                label(
                    "Tab: controls. World / Circuit: return to navigation.",
                    13.0,
                    theme::GRAY,
                ),
                CircuitGuide,
            ));
        });
}

fn spawn_drawers(commands: &mut Commands) {
    for disclosure in [PopoverKind::TimeControls, PopoverKind::LensPicker] {
        let node = Node {
            position_type: PositionType::Absolute,
            left: px(16),
            width: px(720),
            top: if disclosure == PopoverKind::TimeControls {
                px(112)
            } else {
                Val::Auto
            },
            bottom: if disclosure == PopoverKind::LensPicker {
                px(OBSERVER_PANEL_BOTTOM)
            } else {
                Val::Auto
            },
            padding: UiRect::all(px(16)),
            row_gap: px(12),
            flex_direction: FlexDirection::Column,
            display: Display::None,
            ..default()
        };
        commands
            .spawn((
                node,
                ui::plate(),
                ZIndex(12),
                TabGroup::new(50),
                ControlDrawer(disclosure),
                DeclaredSurface::new(SurfaceId::ObserverShell),
            ))
            .with_children(|panel| {
                panel.spawn(row()).with_children(|bar| {
                    bar.spawn(label(
                        if disclosure == PopoverKind::TimeControls {
                            "CAMPAIGN TIME"
                        } else {
                            "MAP LENS"
                        },
                        17.0,
                        theme::YELLOW,
                    ));
                    bar.spawn(Node {
                        flex_grow: 1.0,
                        ..default()
                    });
                    button(bar, "Close", ObserverCommand::Disclosure(disclosure));
                });
                if disclosure == PopoverKind::TimeControls {
                    panel.spawn(block_label(
                        crate::observer_controls::period_advance_help(),
                        14.0,
                        theme::PAPER,
                    ));
                    panel.spawn(row()).with_children(|bar| {
                        button(bar, "Play", ObserverCommand::TogglePlay);
                        button(bar, "Speed", ObserverCommand::Speed);
                        button(bar, "Stop on delivery", ObserverCommand::StopOnDelivery);
                    });
                    panel
                        .spawn((row(), ObserverChrome { organizer: true }))
                        .with_children(|bar| {
                            button(bar, "Previous period", ObserverCommand::PreviousPeriod);
                            button(bar, "Next period", ObserverCommand::NextPeriod);
                            button(bar, "Return Live", ObserverCommand::Live);
                        });
                    panel.spawn(block_label(
                        "Space: play / pause     Enter: advance four weeks     H: inspect trends",
                        12.0,
                        theme::GRAY,
                    ));
                } else {
                    spawn_lens_controls(panel);
                }
            });
    }
}

/// The way to the whole economy of this same game: the full view, which god mode opens to an organizer.
fn spawn_full_view_route(panel: &mut ChildSpawnerCommands) {
    panel.spawn(block_label(
        crate::observer_controls::FULL_VIEW_ROUTE,
        12.0,
        theme::GRAY,
    ));
    panel.spawn(row()).with_children(|bar| {
        button(bar, "Full view [K]", ObserverCommand::Perspective);
        button(bar, "Games to watch", ObserverCommand::ObserverCampaigns);
    });
}

fn spawn_lens_controls(panel: &mut ChildSpawnerCommands) {
    panel.spawn(row()).with_children(|bar| {
        button(
            bar,
            "Employed",
            ObserverCommand::Workforce(WorkforceMetric::Employed),
        );
        button(
            bar,
            "Reserve",
            ObserverCommand::Workforce(WorkforceMetric::Reserve),
        );
    });
    panel.spawn(row()).with_children(|bar| {
        button(
            bar,
            "Economy network",
            ObserverCommand::RoadLayer(RoadLayer::EconomyNetwork),
        );
        button(bar, "Money flows", ObserverCommand::Money);
        button(bar, "Level geography", ObserverCommand::Relationships);
        button(
            bar,
            crate::observer_map3d::readiness::KEY_LABEL,
            ObserverCommand::Readiness,
        );
        button(bar, map_soil::KEY_LABEL, ObserverCommand::Soil);
    });
    spawn_full_view_route(panel);
    panel.spawn(block_label(
        "Network / industry and its trading neighbors",
        12.0,
        theme::GRAY,
    ));
    for group in [
        vec![
            NetworkSector::All,
            NetworkSector::Agriculture,
            NetworkSector::Mining,
        ],
        vec![
            NetworkSector::Manufacturing,
            NetworkSector::Wholesale,
            NetworkSector::Retail,
        ],
        vec![NetworkSector::Production, NetworkSector::Maintenance],
    ] {
        panel.spawn(row()).with_children(|bar| {
            for sector in group {
                button(bar, sector.label(), ObserverCommand::NetworkSector(sector));
            }
        });
    }
    panel.spawn(block_label(
        "Road layer / campaign physical route network",
        12.0,
        theme::GRAY,
    ));
    panel.spawn(row()).with_children(|bar| {
        button(
            bar,
            "Selected paths",
            ObserverCommand::RoadLayer(RoadLayer::SelectedPaths),
        );
        button(
            bar,
            "Captured roads",
            ObserverCommand::RoadLayer(RoadLayer::CapturedRoads),
        );
    });
    panel.spawn(row()).with_children(|bar| {
        for (kind, title) in [
            (MaterialLensKind::ProducedThisPeriod, "Production [5]"),
            (MaterialLensKind::OnHand, "Inventory [6]"),
            (MaterialLensKind::InboundInTransit, "Inbound [7]"),
        ] {
            button(bar, title, ObserverCommand::MaterialLens(kind));
        }
    });
    panel.spawn(block_label(
        "Observed county context / BLS QCEW 2024",
        12.0,
        theme::GRAY,
    ));
    panel.spawn(row()).with_children(|bar| {
        for (metric, title) in EconomyMetric::ALL.into_iter().zip([
            "Jobs [1]",
            "Payroll [2]",
            "Weekly wage [3]",
            "Establishments [4]",
        ]) {
            button(bar, title, ObserverCommand::Lens(metric));
        }
    });
    panel.spawn(block_label(
        crate::observer_map3d::MAP_VIEW_HELP,
        12.0,
        theme::GRAY,
    ));
}

fn spawn_menu(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(38),
                right: percent(6),
                top: percent(8),
                bottom: percent(7),
                padding: UiRect::all(px(26)),
                row_gap: px(16),
                flex_direction: FlexDirection::Column,
                overflow: Overflow::clip(),
                ..default()
            },
            ui::plate(),
            ZIndex(20),
            Visibility::Hidden,
            ObserverMenu,
            TabGroup::modal(),
            DeclaredSurface::new(SurfaceId::ObserverShell),
        ))
        .with_children(|panel| {
            crate::observer_title::spawn_back_button(panel);
            panel
                .spawn((block_label("CAMPAIGNS", 32.0, theme::PAPER), MenuHeading))
                .insert(ObserverFontRole::Display);
            panel
                .spawn((menu_column(), MenuSection(MenuColumn::SavedGames)))
                .with_children(menu_saved_games);
            panel
                .spawn((menu_column(), MenuSection(MenuColumn::Campaigns)))
                .with_children(menu_campaign);
            panel
                .spawn((menu_column(), MenuSection(MenuColumn::Settings)))
                .with_children(menu_settings);
            panel.spawn(label(
                "Completed periods are saved automatically.",
                12.0,
                theme::GRAY,
            ));
        });
}

fn menu_saved_games(panel: &mut ChildSpawnerCommands) {
    panel.spawn((
        Node {
            min_width: px(0),
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            row_gap: px(8),
            ..default()
        },
        ObserverCampaignCatalog,
    ));
    scoped_button(
        panel,
        "Reopen the game you left  [R]",
        ObserverCommand::ReopenCampaign,
        true,
    );
}

fn menu_column() -> Node {
    Node {
        flex_grow: 1.0,
        flex_basis: px(0),
        min_width: px(0),
        min_height: px(0),
        flex_direction: FlexDirection::Column,
        row_gap: px(8),
        overflow: Overflow::scroll_y(),
        ..default()
    }
}

fn menu_campaign(panel: &mut ChildSpawnerCommands) {
    panel.spawn(block_label("National campaigns", 14.0, theme::YELLOW));
    preset_grid(
        panel,
        &[
            ("New national game", ObserverCommand::NewNationalCampaign),
            (
                "Observe national economy",
                ObserverCommand::NewNationalEconomyCampaign,
            ),
        ],
    );
    panel.spawn(block_label("Lead the Wayne Organizing Collective: organize workplaces, call strikes and stand in county elections. The observer campaign opens the national accounts.", 12.0, theme::GRAY));
    panel.spawn(block_label("Statewide Michigan", 14.0, theme::YELLOW));
    preset_grid(
        panel,
        &[
            ("Baseline", ObserverCommand::NewStatewideBaselineCampaign),
            (
                "Freight constrained",
                ObserverCommand::NewStatewideFreightConstraintCampaign,
            ),
            (
                "Packaging shortage",
                ObserverCommand::NewStatewidePackagingShortageCampaign,
            ),
            (
                "Both constraints",
                ObserverCommand::NewStatewideBothCampaign,
            ),
        ],
    );
    panel.spawn(block_label("Wayne maintenance", 14.0, theme::YELLOW));
    preset_grid(
        panel,
        &[
            (
                "Baseline",
                ObserverCommand::NewStatewideMaintenanceBaselineCampaign,
            ),
            (
                "Labor shortage",
                ObserverCommand::NewStatewideMaintenanceLaborShortageCampaign,
            ),
            (
                "Parts shortage",
                ObserverCommand::NewStatewideMaintenancePartsShortageCampaign,
            ),
            (
                "Both constraints",
                ObserverCommand::NewStatewideMaintenanceBothCampaign,
            ),
        ],
    );
    panel.spawn(block_label("Regional proofs", 14.0, theme::YELLOW));
    preset_grid(
        panel,
        &[
            ("Standard [N]", ObserverCommand::NewCampaign),
            ("Delayed [D]", ObserverCommand::NewDelayedCampaign),
            (
                "Shared freight — ample",
                ObserverCommand::NewSharedFreightAmpleCampaign,
            ),
            (
                "Shared freight — constrained",
                ObserverCommand::NewSharedFreightConstrainedCampaign,
            ),
        ],
    );
    panel.spawn(block_label(
        "A new campaign preserves your existing world.",
        12.0,
        theme::GRAY,
    ));
}

fn preset_grid(panel: &mut ChildSpawnerCommands, presets: &[(&str, ObserverCommand)]) {
    panel
        .spawn(Node {
            display: Display::Grid,
            grid_template_columns: RepeatedGridTrack::flex(2, 1.0),
            column_gap: px(8),
            row_gap: px(8),
            min_width: px(0),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|grid| {
            for (title, command) in presets {
                scoped_button(grid, title, *command, true);
            }
        });
}

fn menu_settings(panel: &mut ChildSpawnerCommands) {
    panel.spawn(block_label(
        "Tab / Shift+Tab: select a setting. Left / Right: change it. Enter: next value. Page Up / Down: read. Escape: back.",
        12.0,
        theme::GRAY,
    ));
    // The settings module fills this list with its sections and rows (`crate::settings`).
    panel.spawn(crate::settings::page_slot());
    crate::organizer::interface_tour::settings_button(panel);
    scoped_button(
        panel,
        "Verification details +",
        ObserverCommand::Evidence,
        true,
    );
    panel.spawn((
        block_label("", 11.0, theme::GRAY),
        ObserverText::EvidenceDetails,
        VerificationDetails,
        ObserverFocusTarget::reading(None),
    ));
}

fn spawn_shell(
    mut commands: Commands,
    atlas: Res<CountyAtlas>,
    mut selected: ResMut<SelectedCounty>,
) {
    if selected.0.is_none() {
        selected.0 = (0..atlas.len()).find(|index| {
            atlas
                .county(*index)
                .is_some_and(|county| county.fips == "26163")
        });
    }
    commands.spawn((
        Camera2d,
        Camera {
            order: 10,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        RenderLayers::layer(31),
        IsDefaultUiCamera,
        ObserverUiCamera,
    ));
    spawn_hud(&mut commands);
    spawn_inspector(&mut commands);
    trail::spawn(&mut commands);
    spawn_footer(&mut commands);
    spawn_drawers(&mut commands);
    spawn_menu(&mut commands);
    commands.spawn((
        label("", 14.0, theme::PAPER),
        Node {
            position_type: PositionType::Absolute,
            left: px(30),
            top: px(crate::observer_layout::UNDER_THE_BARS + 56.0),
            ..default()
        },
        ZIndex(5),
        ObserverText::Hover,
    ));
    commands.spawn((
        label("", 13.0, theme::YELLOW),
        Node {
            position_type: PositionType::Absolute,
            left: px(32),
            bottom: px(84),
            padding: UiRect::all(px(8)),
            ..default()
        },
        BackgroundColor(theme::INK),
        ZIndex(30),
        ControlHint,
    ));
}

#[derive(EntityEvent)]
#[entity_event(propagate, auto_propagate)]
struct ScrollPanel {
    entity: Entity,
    delta: f32,
}

fn scroll_input(
    mut wheel: MessageReader<MouseWheel>,
    hover: Res<HoverMap>,
    mut commands: Commands,
) {
    for event in wheel.read() {
        let delta = -event.y
            * if event.unit == MouseScrollUnit::Line {
                28.0
            } else {
                1.0
            };
        for map in hover.values() {
            for entity in map.keys() {
                commands.trigger(ScrollPanel {
                    entity: *entity,
                    delta,
                });
            }
        }
    }
}

fn scroll_panel(
    mut event: On<ScrollPanel>,
    mut nodes: Query<(&Node, &ComputedNode, &mut ScrollPosition)>,
) {
    let Ok((node, computed, mut position)) = nodes.get_mut(event.entity) else {
        return;
    };
    if node.overflow.y != OverflowAxis::Scroll {
        return;
    }
    let maximum = ((computed.content_size().y - computed.size().y)
        * computed.inverse_scale_factor())
    .max(0.0);
    let next = (position.y + event.delta).clamp(0.0, maximum);
    if next.to_bits() != position.y.to_bits() {
        position.y = next;
        event.propagate(false);
    }
}

fn pointer_buttons(
    buttons: Query<(&Interaction, &ObserverButton), Changed<Interaction>>,
    state: ShellControls,
    mut commands: MessageWriter<ObserverCommand>,
) {
    for (interaction, button) in &buttons {
        if *interaction == Interaction::Pressed {
            dispatch_button(*button, &state, &mut commands);
        }
    }
}

/// The warning and the introduction cover everything beneath them.
fn covered_by_splash(at: NavigationSnapshot) -> bool {
    matches!(at.screen(), Screen::Warning | Screen::Intro)
}

/// A menu stands in front of the world: everywhere but the live world and the comparison page.
fn menu_in_front(at: NavigationSnapshot) -> bool {
    !at.world_live() && !at.comparing()
}

/// The menu column a position shows; `None` where the title's home page or a cover shows none.
///
/// The comparison page keeps the saved-games column it covers. The game shows a column only
/// under the in-game settings: the pause menu is a dialog of its own.
fn menu_column_at(at: NavigationSnapshot) -> Option<MenuColumn> {
    match at.screen() {
        Screen::Warning | Screen::Intro => None,
        Screen::Title => match at.title_page() {
            Some(TitleMenu::SavedGames | TitleMenu::Comparison) => Some(MenuColumn::SavedGames),
            Some(TitleMenu::Campaigns) => Some(MenuColumn::Campaigns),
            Some(TitleMenu::Settings) => Some(MenuColumn::Settings),
            Some(TitleMenu::Home) | None => None,
        },
        Screen::InGame => (at.overlay() == Some(Overlay::Settings)).then_some(MenuColumn::Settings),
    }
}

/// Whether the settings page is in front: the title's settings page or the in-game settings.
pub(crate) fn settings_page_shows(at: NavigationSnapshot) -> bool {
    menu_in_front(at) && menu_column_at(at) == Some(MenuColumn::Settings)
}

/// What the menu shows at a position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MenuPresentation {
    /// The menu root.
    root: Visibility,
    /// The one column that has `Display::Flex`, even while the root is hidden.
    column: Option<MenuColumn>,
    /// The heading's caption.
    caption: &'static str,
}

/// The menu root, its column and its heading at a position.
fn menu_presentation(at: NavigationSnapshot) -> MenuPresentation {
    let column = menu_column_at(at);
    MenuPresentation {
        root: if menu_in_front(at) && column.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        },
        column,
        caption: match column {
            None => "",
            Some(MenuColumn::SavedGames) => "LOAD GAME",
            Some(MenuColumn::Campaigns) => "OBSERVER CAMPAIGNS",
            Some(MenuColumn::Settings) => "SETTINGS",
        },
    }
}

/// Whether a button's own scope is the one in front: a menu button in a menu, a world button in
/// the live world. Nothing is in scope under the splash or the comparison page.
fn button_scope_active(button: ObserverButton, at: NavigationSnapshot) -> bool {
    !covered_by_splash(at) && !at.comparing() && button.in_menu == menu_in_front(at)
}

fn button_visible(
    button: ObserverButton,
    at: NavigationSnapshot,
    ui: &ObserverUiState,
    session: &ObserverSession,
    view: Option<Workspace>,
    lens_row: Visibility,
) -> bool {
    if !button_scope_active(button, at) {
        return false;
    }
    if button.in_menu {
        return true;
    }
    let map = view == Some(Workspace::Map);
    let map_lenses = lens_row == Visibility::Visible;
    match button.command {
        ObserverCommand::TogglePlay | ObserverCommand::Speed | ObserverCommand::StopOnDelivery => {
            at.popover() == Some(Popover::TimeControls)
        }
        ObserverCommand::Money
        | ObserverCommand::Relationships
        | ObserverCommand::Readiness
        | ObserverCommand::Soil
        | ObserverCommand::RoadLayer(_)
        | ObserverCommand::NetworkSector(_)
        | ObserverCommand::Workforce(_)
        | ObserverCommand::Lens(_)
        | ObserverCommand::MaterialLens(_)
        | ObserverCommand::ObserverCampaigns => {
            map_lenses && at.popover() == Some(Popover::LensPicker)
        }
        ObserverCommand::CycleGood(_) => map_lenses && matches!(ui.lens, MapLens::Material { .. }),
        ObserverCommand::PreviousPeriod | ObserverCommand::NextPeriod | ObserverCommand::Live => {
            at.shows_history()
                || session.viewed_tick < session.durable_tick
                || (view == Some(Workspace::Organizer)
                    && at.popover() == Some(Popover::TimeControls))
        }
        ObserverCommand::EconomicDetails | ObserverCommand::Archive => {
            map && !at.shows_dossier() && !at.shows_history()
        }
        ObserverCommand::Disclosure(PopoverKind::LensPicker) => map_lenses,
        ObserverCommand::WholeCountry => map && at.map_level().and_then(MapLevel::state).is_some(),
        ObserverCommand::CountyWeb => map,
        ObserverCommand::OpenSelectedState => map && at.map_level() == Some(MapLevel::Country),
        _ => true,
    }
}

fn menu_scope_visible(button: ObserverButton, at: NavigationSnapshot) -> bool {
    if !button.in_menu {
        return true;
    }
    let column = match button.command {
        ObserverCommand::Perspective
        | ObserverCommand::UiScale
        | ObserverCommand::ReducedMotion
        | ObserverCommand::MusicVolume
        | ObserverCommand::EffectsVolume
        | ObserverCommand::MusicTrack
        | ObserverCommand::Evidence => MenuColumn::Settings,
        ObserverCommand::ReopenCampaign => MenuColumn::SavedGames,
        _ => MenuColumn::Campaigns,
    };
    (at.screen() == Screen::Title
        || (at.screen() == Screen::InGame && column == MenuColumn::Settings))
        && menu_column_at(at) == Some(column)
}

fn dispatch_button(
    button: ObserverButton,
    state: &ShellControls,
    commands: &mut MessageWriter<ObserverCommand>,
) {
    let at = state.position.snapshot();
    if !at.touring()
        && button_visible(
            button,
            at,
            &state.ui,
            &state.session,
            state.position.workspace(),
            state.lens_row_visibility(),
        )
        && menu_scope_visible(button, at)
    {
        // The canonical observer command handler still admits or refuses the request.
        commands.write(button.command);
    }
}

fn keyboard_button(
    event: On<ObserverKeyboardActivate>,
    buttons: Query<(&ObserverButton, &ObserverFocusTarget)>,
    state: ShellControls,
    mut commands: MessageWriter<ObserverCommand>,
) {
    let Ok((button, target)) = buttons.get(event.entity) else {
        return;
    };
    if event.context == target.context {
        dispatch_button(*button, &state, &mut commands);
    }
}

#[derive(SystemParam)]
struct ShellControls<'w, 's> {
    ui: Res<'w, ObserverUiState>,
    session: Res<'w, ObserverSession>,
    frame: Res<'w, ObserverFrame>,
    position: Navigation<'w>,
    productions: Query<'w, 's, Entity, With<ProductionRoot>>,
    tours: Query<'w, 's, Entity, With<TourRoot>>,
}

impl ShellControls<'_, '_> {
    fn lens_row_visibility(&self) -> Visibility {
        if self.position.workspace() == Some(Workspace::Map)
            && !self.position.shows_history()
            && !self.position.shows_dossier()
            && self.position.world_live()
            && (self.session.viewed_tick == self.session.durable_tick
                || (self.session.viewed_tick < self.session.durable_tick
                    && self.position.perspective() == Perspective::FullObserver
                    && self.frame.for_session(&self.session).is_some()))
        {
            Visibility::Visible
        } else {
            Visibility::Hidden
        }
    }
}

fn sync_focus_policy(
    state: ShellControls,
    menus: Query<Entity, With<ObserverMenu>>,
    warnings: Query<Entity, With<ObserverWarningRoot>>,
    comparisons: Query<Entity, With<ComparisonPanel>>,
    organizer_inspectors: Query<Entity, With<OrganizerInspectorRoot>>,
    mut policy: ResMut<ObserverFocusPolicy>,
) {
    let at = state.position.snapshot();
    policy.set_if_neq(ObserverFocusPolicy {
        context: Some(state.session.context()),
        // The intro is tested first, so the warning is the only splash left for the second arm.
        modal: if at.screen() == Screen::Intro {
            state.productions.single().ok()
        } else if at.screen() == Screen::Warning {
            warnings.single().ok()
        } else if at.comparing() {
            comparisons.single().ok()
        } else if menu_in_front(at) {
            // The home page's plate and the pause dialog own their keys; the client names no
            // modal root for them.
            if at.title_page() == Some(TitleMenu::Home) || at.overlay() == Some(Overlay::PauseMenu)
            {
                None
            } else {
                menus.single().ok()
            }
        } else if at.touring() {
            state.tours.single().ok()
        } else if state.position.workspace() == Some(Workspace::Organizer)
            && state.position.inspector().is_reading()
        {
            organizer_inspectors.single().ok()
        } else {
            None
        },
    });
}

#[cfg(test)]
pub(crate) fn install_shell_focus_policy(app: &mut App) {
    app.init_resource::<ObserverFrame>().add_systems(
        PreUpdate,
        sync_focus_policy.in_set(ObserverFocusSystems::Eligibility),
    );
}

fn sync_focus_targets(
    state: ShellControls,
    mut targets: Query<(
        &mut ObserverFocusTarget,
        Option<&ObserverButton>,
        Option<&ObserverText>,
    )>,
) {
    let map_lenses = state.lens_row_visibility();
    let at = state.position.snapshot();
    for (mut target, button, reading) in &mut targets {
        let mut next = target.clone();
        if let Some(button) = button {
            next.available = !at.touring()
                && button_visible(
                    *button,
                    at,
                    &state.ui,
                    &state.session,
                    state.position.workspace(),
                    map_lenses,
                )
                && menu_scope_visible(*button, at)
                && observer_controls::availability(
                    button.command,
                    &state.session,
                    state.position.god_mode(),
                ) == ControlAvailability::Enabled;
        } else if let Some(reading) = reading {
            let scope_visible = !covered_by_splash(at) && !at.comparing() && !at.touring();
            next.available = scope_visible
                && match reading {
                    // Past the scope test the menu is in front exactly when the world is not live.
                    ObserverText::Clock => at.world_live(),
                    // The settings column exists only under a menu, so no menu test is left.
                    ObserverText::EvidenceDetails => {
                        state.ui.evidence_open && menu_column_at(at) == Some(MenuColumn::Settings)
                    }
                    ObserverText::Production | ObserverText::Measures => {
                        inspector_visibility(at) == Visibility::Visible
                            && (!matches!(reading, ObserverText::Measures)
                                || state.ui.economic_details_open)
                            && state.frame.for_session(&state.session).is_some()
                    }
                    _ => false,
                };
            next.context = Some(state.session.context());
        } else {
            continue;
        }
        target.set_if_neq(next);
    }
}

type PaintedButtons<'w, 's> = Query<
    'w,
    's,
    (
        &'static Interaction,
        &'static ObserverButton,
        &'static mut Block,
        &'static mut Node,
    ),
    Without<ControlHint>,
>;
type HintText<'w, 's> = Query<
    'w,
    's,
    (&'static mut Text, &'static mut Node),
    (
        With<ControlHint>,
        Without<ObserverButtonCaption>,
        Without<ObserverButton>,
    ),
>;

#[derive(SystemParam)]
struct ButtonPaint<'w, 's> {
    buttons: PaintedButtons<'w, 's>,
    captions: Query<
        'w,
        's,
        (
            &'static ObserverButtonCaption,
            &'static mut Text,
            &'static mut TextColor,
        ),
        Without<ControlHint>,
    >,
    hints: HintText<'w, 's>,
}

fn caption(
    command: ObserverCommand,
    state: &ObserverSession,
    at: NavigationSnapshot,
    ui: &ObserverUiState,
) -> Option<String> {
    Some(match command {
        ObserverCommand::TogglePlay => format!(
            "{} [Space]",
            observer_controls::turn_presentation(state).play_label
        ),
        ObserverCommand::Step => observer_controls::turn_presentation(state).step_label,
        ObserverCommand::Quit => if state.quit_requested {
            "Closing game..."
        } else {
            "Quit game [Q]"
        }
        .to_owned(),
        ObserverCommand::Speed => format!("Speed: {}s delay", state.periods_per_second.recip()),
        ObserverCommand::StopOnDelivery => format!(
            "Stop on delivery: {}",
            if ui.stop_on_delivery { "ON" } else { "OFF" }
        ),
        ObserverCommand::History => {
            format!("History {} [H]", if at.shows_history() { "-" } else { "+" })
        }
        ObserverCommand::EconomicDetails => format!(
            "Economic readings {}",
            if ui.economic_details_open { "-" } else { "+" }
        ),
        ObserverCommand::Evidence => format!(
            "Verification details {}",
            if ui.evidence_open { "-" } else { "+" }
        ),
        _ => return None,
    })
}

fn paint_buttons(
    ui: Res<ObserverUiState>,
    position: Navigation,
    state: Res<ObserverSession>,
    feedback: Res<ObserverFeedback>,
    mut paint: ButtonPaint,
) {
    let mut hint = feedback.message;
    let at = position.snapshot();
    for (interaction, button, mut block, mut node) in &mut paint.buttons {
        if matches!(button.command, ObserverCommand::CycleGood(_)) {
            let display = if position.workspace() == Some(Workspace::Map)
                && matches!(&ui.lens, MapLens::Material { .. })
            {
                Display::Flex
            } else {
                Display::None
            };
            if node.display != display {
                node.display = display;
            }
        }
        let available =
            observer_controls::availability(button.command, &state, position.god_mode());
        let active_scope = button_scope_active(*button, at);
        if active_scope && *interaction != Interaction::None {
            if let ControlAvailability::Disabled(reason) = available {
                hint = Some(reason);
            }
        }
        let selected = match (button.command, &ui.lens) {
            (ObserverCommand::Money, MapLens::Money)
            | (ObserverCommand::Readiness, MapLens::Readiness)
            | (ObserverCommand::Soil, MapLens::Soil)
            | (ObserverCommand::Relationships, MapLens::Relationships) => true,
            (ObserverCommand::RoadLayer(layer), _) => layer == ui.road_layer,
            (ObserverCommand::NetworkSector(sector), _) => sector == ui.network_sector,
            (ObserverCommand::Workforce(metric), MapLens::Workforce(current)) => metric == *current,
            (ObserverCommand::EconomicDetails, _) => ui.economic_details_open,
            (ObserverCommand::Lens(metric), MapLens::Qcew(current)) => metric == *current,
            (ObserverCommand::MaterialLens(kind), MapLens::Material { kind: current, .. }) => {
                kind == *current
            }
            (ObserverCommand::Disclosure(value), _) => at.popover() == Some(Popover::from(value)),
            (ObserverCommand::History, _) => at.shows_history(),
            (ObserverCommand::Archive, _) => at.shows_dossier(),
            _ => false,
        };
        let enabled = active_scope && available == ControlAvailability::Enabled;
        let stand = if !enabled {
            Stand::Shut
        } else if matches!(button.command, ObserverCommand::Step) {
            Stand::Next
        } else if selected {
            Stand::Chosen
        } else {
            Stand::Ready
        };
        block.set_if_neq(Block::new(command_accent(button.command)).standing(stand));
    }
    for (marker, mut text, mut color) in &mut paint.captions {
        if state.is_changed() || ui.is_changed() || position.is_changed() || text.is_added() {
            if let Some(value) = caption(marker.0, &state, at, &ui) {
                text.set_if_neq(Text::new(value));
            }
        }
        color.set_if_neq(TextColor(
            if observer_controls::availability(marker.0, &state, position.god_mode())
                == ControlAvailability::Enabled
            {
                theme::PAPER
            } else {
                theme::GRAY.with_alpha(0.65)
            },
        ));
    }
    for (mut text, mut node) in &mut paint.hints {
        text.set_if_neq(Text::new(hint.unwrap_or_default()));
        let display = if hint.is_some() && !covered_by_splash(at) {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

type DisclosureRows<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Node,
        Option<&'static MapLensControls>,
        Option<&'static CircuitGuide>,
        Option<&'static ControlDrawer>,
        Option<&'static HistoryControls>,
        Option<&'static VerificationDetails>,
    ),
    Or<(
        With<MapLensControls>,
        With<CircuitGuide>,
        With<ControlDrawer>,
        With<HistoryControls>,
        With<VerificationDetails>,
    )>,
>;

fn paint_view_controls(state: ShellControls, mut rows: DisclosureRows) {
    let ShellControls {
        ui,
        session,
        frame,
        position,
        ..
    } = &state;
    // The drawers follow the popover, so a move in the tree repaints them as `ui` once did.
    if !(position.is_changed()
        || ui.is_changed()
        || session.is_changed()
        || frame.is_changed()
        || position.is_changed())
    {
        return;
    }
    let map_lenses = state.lens_row_visibility() == Visibility::Visible;
    for (mut node, map, circuit, drawer, history, evidence) in &mut rows {
        let visible = if let Some(drawer) = drawer {
            // A popover exists only over the live world, so no menu or cover test is left.
            position.popover() == Some(Popover::from(drawer.0))
                && (drawer.0 != PopoverKind::LensPicker || map_lenses)
        } else if map.is_some() {
            map_lenses
        } else if circuit.is_some() {
            position.workspace() == Some(Workspace::Production)
                && !position.shows_history()
                && session.viewed_tick == session.durable_tick
        } else if history.is_some() {
            position.shows_history() || session.viewed_tick < session.durable_tick
        } else {
            evidence.is_some() && ui.evidence_open
        };
        node.display = if visible {
            Display::Flex
        } else {
            Display::None
        };
    }
}

fn expire_feedback(time: Res<Time>, mut feedback: ResMut<ObserverFeedback>) {
    if feedback.message.is_some() && time.elapsed_secs_f64() >= feedback.expires_at {
        feedback.message = None;
    }
}

fn menu_shortcuts(
    keys: &ButtonInput<KeyCode>,
    claimed: &ObserverKeyboardClaim,
    at: NavigationSnapshot,
    commands: &mut MessageWriter<ObserverCommand>,
) {
    for (key, command) in [
        (KeyCode::Escape, ObserverCommand::Menu),
        (KeyCode::KeyC, ObserverCommand::Menu),
        (KeyCode::KeyN, ObserverCommand::NewCampaign),
        (KeyCode::KeyR, ObserverCommand::ReopenCampaign),
        (KeyCode::KeyQ, ObserverCommand::Quit),
        (KeyCode::KeyD, ObserverCommand::NewDelayedCampaign),
        (KeyCode::KeyU, ObserverCommand::UiScale),
        (KeyCode::KeyM, ObserverCommand::ReducedMotion),
        (KeyCode::KeyB, ObserverCommand::MusicVolume),
        (KeyCode::KeyF, ObserverCommand::EffectsVolume),
        (KeyCode::KeyJ, ObserverCommand::MusicTrack),
        (KeyCode::KeyE, ObserverCommand::StopOnDelivery),
        (KeyCode::KeyK, ObserverCommand::Perspective),
    ] {
        if keys.just_pressed(key)
            && !claimed.claimed(key)
            && command != ObserverCommand::Menu
            && menu_scope_visible(
                ObserverButton {
                    command,
                    in_menu: true,
                },
                at,
            )
        {
            commands.write(command);
        }
    }
}

/// The keys of the live world. A focused button keeps Enter, Space and the reading keys, a focused
/// note keeps every key, and the rest stay the world's, so a click on a button takes no key away.
fn world_shortcuts(
    keys: &ButtonInput<KeyCode>,
    claimed: &ObserverKeyboardClaim,
    commands: &mut MessageWriter<ObserverCommand>,
) {
    // With Shift a digit's key writes a sign, and a sign is a key of its own: "$" opens the market.
    let shifted = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    for (key, command) in [
        (KeyCode::Space, ObserverCommand::TogglePlay),
        (KeyCode::Enter, ObserverCommand::Step),
        (KeyCode::BracketLeft, ObserverCommand::PreviousPeriod),
        (KeyCode::BracketRight, ObserverCommand::NextPeriod),
        (KeyCode::KeyK, ObserverCommand::Perspective),
        (KeyCode::KeyI, ObserverCommand::Archive),
        (KeyCode::KeyT, ObserverCommand::Speed),
        (KeyCode::KeyH, ObserverCommand::History),
        (
            KeyCode::Digit5,
            ObserverCommand::MaterialLens(MaterialLensKind::ProducedThisPeriod),
        ),
        (
            KeyCode::Digit6,
            ObserverCommand::MaterialLens(MaterialLensKind::OnHand),
        ),
        (
            KeyCode::Digit7,
            ObserverCommand::MaterialLens(MaterialLensKind::InboundInTransit),
        ),
        (KeyCode::Digit8, ObserverCommand::Readiness),
        (KeyCode::Digit9, ObserverCommand::Soil),
        (KeyCode::Comma, ObserverCommand::CycleGood(true)),
        (KeyCode::Period, ObserverCommand::CycleGood(false)),
        (
            KeyCode::Digit1,
            ObserverCommand::Lens(EconomyMetric::Employment),
        ),
        (
            KeyCode::Digit2,
            ObserverCommand::Lens(EconomyMetric::Payroll),
        ),
        (
            KeyCode::Digit3,
            ObserverCommand::Lens(EconomyMetric::WeeklyWage),
        ),
        (
            KeyCode::Digit4,
            ObserverCommand::Lens(EconomyMetric::Establishments),
        ),
    ] {
        if keys.just_pressed(key) && !claimed.claimed(key) && !(shifted && lens_digit(key)) {
            commands.write(command);
        }
    }
}

/// The digits that choose a lens of the map.
const fn lens_digit(key: KeyCode) -> bool {
    matches!(
        key,
        KeyCode::Digit1
            | KeyCode::Digit2
            | KeyCode::Digit3
            | KeyCode::Digit4
            | KeyCode::Digit5
            | KeyCode::Digit6
            | KeyCode::Digit7
            | KeyCode::Digit8
            | KeyCode::Digit9
    )
}

#[derive(SystemParam)]
pub(crate) struct KeyboardContext<'w> {
    position: Navigation<'w>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    claimed: Res<'w, ObserverKeyboardClaim>,
    scope: Option<Res<'w, CountyMapScope>>,
    atlas: Option<Res<'w, CountyAtlas>>,
    selected: ResMut<'w, SelectedCounty>,
}

pub(crate) fn keyboard(
    context: KeyboardContext,
    mut commands: MessageWriter<ObserverCommand>,
    mut navigation: Commands,
) {
    let KeyboardContext {
        position,
        keys,
        claimed,
        scope,
        atlas,
        mut selected,
    } = context;
    if covered_by_splash(position.snapshot()) || position.comparing() || position.touring() {
        return;
    }
    // Past the cover and comparison test the menu is in front exactly when the world is not live.
    let world_live = position.world_live();
    if world_live
        && position.workspace() == Some(Workspace::Organizer)
        && position.inspector().is_reading()
    {
        return;
    }
    if world_live && keys.just_pressed(KeyCode::Escape) && !claimed.claimed(KeyCode::Escape) {
        commands.write(position
                .popover()
                .and_then(PopoverKind::of)
                // On the map Escape first leaves the open state for the country.
                .map_or(
                    if position.workspace() == Some(Workspace::Map)
                        && position.open_state().is_some()
                    {
                        ObserverCommand::WholeCountry
                    } else {
                        ObserverCommand::Menu
                    },
                    ObserverCommand::Disclosure,
                ));
        return;
    }
    if !world_live {
        menu_shortcuts(&keys, &claimed, position.snapshot(), &mut commands);
        return;
    }
    if position.workspace() == Some(Workspace::Organizer) {
        for (key, action) in [
            (
                KeyCode::KeyP,
                OrganizerAction::Inspect(OrganizerInspector::Evidence),
            ),
            (KeyCode::KeyI, OrganizerAction::ArchiveWorkplace),
        ] {
            // Reading and action focus retain navigation; editable notes claim their letters.
            if keys.just_pressed(key) && !claimed.claimed(key) {
                navigation.trigger(crate::organizer::ui::OrganizerActionRequested(action));
                return;
            }
        }
    }
    world_shortcuts(&keys, &claimed, &mut commands);
    if claimed.blocks_world_shortcuts() {
        return;
    }
    if position.workspace() != Some(Workspace::Map) {
        return;
    }
    if keys.just_pressed(KeyCode::KeyO)
        && !claimed.claimed(KeyCode::KeyO)
        && position.open_state().is_none()
    {
        commands.write(ObserverCommand::OpenSelectedState);
    }
    if !claimed.claimed(KeyCode::ArrowLeft)
        && (keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::ArrowRight))
    {
        let forward = keys.just_pressed(KeyCode::ArrowRight);
        if let Some(next) = scope.as_ref().zip(atlas).and_then(|(scope, atlas)| {
            scope.adjacent(&atlas, position.open_state(), selected.0, forward)
        }) {
            selected.0 = Some(next);
        }
    }
}

#[must_use]
pub fn grouped(value: u64) -> String {
    crate::human_numbers::grouped(u128::from(value))
}

#[must_use]
pub fn format_lens_reading(reading: CountyLensReading, unit: &str) -> String {
    match reading {
        CountyLensReading::Available(value) => format!("{} {unit}", grouped(value)),
        CountyLensReading::Unavailable(reason) => reason.label().to_owned(),
    }
}

fn county_circuit_intro(snapshot: &ProductionSnapshot, county: Option<&str>) -> String {
    let Some(county) = county else {
        return "Select a county to follow its work and dependencies.".into();
    };
    let available = snapshot.sites.iter().any(|site| site.is_in_county(county));
    if !available {
        return "No production relationships are modeled here yet. The Archive contains the observed county context.".into();
    }
    "Choose a cohort to follow its commodities, freight and workers in Circuit.".into()
}

fn county_developments(snapshot: Option<&ObserverEconomySnapshot>, county: &str) -> String {
    let Some(snapshot) = snapshot else {
        return "Awaiting this period's observation.".into();
    };
    let Some(production) = snapshot.production.as_ref() else {
        return "Material developments are not disclosed in this observation.".into();
    };
    if snapshot.resolve_tick == 0 {
        return "Opening period. No completed production period yet.".into();
    }
    let county_sites: BTreeSet<_> = production
        .sites
        .iter()
        .filter(|site| site.is_in_county(county))
        .map(|site| site.id.as_str())
        .collect();
    let developments: Vec<_> = production
        .events
        .iter()
        .filter(|event| {
            event.period == snapshot.resolve_tick
                && event
                    .subject_site_ids
                    .iter()
                    .any(|id| county_sites.contains(id.as_str()))
        })
        .take(5)
        .map(|event| event.description.as_str())
        .collect();
    if developments.is_empty() {
        return format!(
            "Period {}: no production developments are disclosed for this county in this observation. This does not establish that nothing changed. Open History or the cited Archive.",
            snapshot.resolve_tick
        );
    }
    let mut text = format!("Period {} · reported developments", snapshot.resolve_tick);
    for description in developments.iter().take(4) {
        text.push_str("\n• ");
        text.push_str(description);
    }
    if developments.len() > 4 {
        text.push_str("\nMore reported developments are available in History.");
    }
    text
}

fn world_developments(
    snapshot: Option<&ObserverEconomySnapshot>,
    county: Option<&str>,
    organizer: Option<&OrganizerClient>,
    session: &ObserverSession,
) -> String {
    let Some(county) = county else {
        return String::new();
    };
    let earned = (session.organizer_enabled
        && county == "26163"
        && snapshot.is_none_or(|snapshot| snapshot.production.is_none()))
    .then(|| {
        organizer
            .and_then(|client| crate::organizer::workspace_copy::world_reports(client, session))
    })
    .flatten();
    earned.unwrap_or_else(|| county_developments(snapshot, county))
}

#[derive(SystemParam)]
struct ShellState<'w> {
    state: Res<'w, ObserverSession>,
    frame: Res<'w, ObserverFrame>,
    organizer: Option<Res<'w, OrganizerClient>>,
    ui: Res<'w, ObserverUiState>,
    position: Navigation<'w>,
    atlas: Res<'w, CountyAtlas>,
    selected: Res<'w, SelectedCounty>,
    hovered: Res<'w, HoveredCounty>,
    dossier: Option<Res<'w, ActiveCountyDossier>>,
    dossier_refresh: Option<Res<'w, DossierRefresh>>,
    dossier_fetch: Option<Res<'w, DossierFetchState>>,
}

impl ShellState<'_> {
    fn needs_repaint(&self) -> bool {
        self.state.is_changed()
            || self.frame.is_changed()
            || self
                .organizer
                .as_ref()
                .is_some_and(DetectChanges::is_changed)
            || self.ui.is_changed()
            || self.position.is_changed()
            || self.selected.is_changed()
            || self.hovered.is_changed()
            || self.position.is_changed()
            || self.dossier.as_ref().is_some_and(DetectChanges::is_changed)
            || self
                .dossier_refresh
                .as_ref()
                .is_some_and(DetectChanges::is_changed)
            || self
                .dossier_fetch
                .as_ref()
                .is_some_and(DetectChanges::is_changed)
    }
}

fn archive_page_status(
    read: Option<&babylon_persistence::archive_revision::ArchiveDossierRead>,
    selected: bool,
    read_failed: bool,
) -> String {
    use babylon_persistence::archive_revision::ArchiveDossierState;
    match read.map(|read| &read.state) {
        Some(ArchiveDossierState::Ready {
            verified_through_tick,
            ..
        }) => format!("Archive verified for period {verified_through_tick}"),
        Some(ArchiveDossierState::Pending { .. }) => "Archive pending".into(),
        Some(ArchiveDossierState::Unavailable(_)) => "Archive unavailable".into(),
        None if read_failed => "Archive read failed".into(),
        None if selected => "Archive awaiting page".into(),
        None => "Archive: select a county".into(),
    }
}

fn paint_pending_status(
    progress: Option<Res<OperationProgress>>,
    mut texts: Query<(&ObserverText, &mut Text)>,
) {
    let Some(caption) = progress.as_deref().and_then(OperationProgress::caption) else {
        return;
    };
    for (kind, mut text) in &mut texts {
        if matches!(kind, ObserverText::Status) {
            text.set_if_neq(Text::new(&caption));
        }
    }
}

fn status_with_organizer_message(
    status: &str,
    organizer: Option<&OrganizerClient>,
    state: &ObserverSession,
) -> String {
    organizer
        .and_then(|client| client.paused_message_for(state))
        .map_or_else(
            || status.to_owned(),
            |message| format!("{status} {message}"),
        )
}

fn lens_source(selected: &MapLens, lens: &MapLensProjection) -> String {
    match selected {
                MapLens::Workforce(_) => format!("{}\nPeople are counted once per owner workforce pool. Select a county, then a cohort to follow its circuit. Reference sectors have no modeled workforce account.", lens.evidence),
                MapLens::Money => "Each ribbon joins the recorded origin and destination. A county anchor represents the account location or catchment hub.".into(),
                MapLens::Readiness => crate::observer_map3d::readiness::help(),
                MapLens::Soil => map_soil::help(),
                MapLens::Relationships => "County geography anchors aggregate owners. Solid lines follow captured physical roads; dashed lines identify schematic supply relations. County terminals do not locate factories.".into(),
                MapLens::Qcew(_) => "OBSERVED | BLS QCEW | 2024 annual\nJobs are annual averages; weekly wages are means. Monetary values are dollars, not physical output.".into(),
                MapLens::Material {kind, ..} => format!("{}\n{}\nZero is a measured account; unavailable and unmodeled counties have no numeric reading.", lens.evidence, match kind {MaterialLensKind::ProducedThisPeriod => "Output in the selected period; foundation has no production receipt.",MaterialLensKind::OnHand => "Stock held at the end of the selected period. Commodities remain with the disclosed owner until transfer or final-demand fulfillment.",MaterialLensKind::InboundInTransit => "Actual lots destined for disclosed accounts at this hub, counted once. This is not traffic passing through the county."}),
            }
}

fn repaint(
    shell: ShellState,
    mut texts: Query<(&ObserverText, &mut Text)>,
    mut inspectors: Query<&mut Visibility, (With<ObserverInspector>, Without<ObserverMenu>)>,
) {
    if !shell.needs_repaint() {
        return;
    }
    let ShellState {
        state,
        frame,
        organizer,
        ui,
        position,
        atlas,
        selected,
        hovered,
        dossier,
        dossier_refresh,
        dossier_fetch,
    } = shell;
    let county = selected.0.and_then(|index| atlas.county(index));
    let installed = frame.for_session(&state);
    let archive = dossier.as_ref().and_then(|dossier| {
        dossier.for_observer(
            &state,
            &frame,
            dossier_refresh.as_ref()?.0,
            county.as_ref()?.fips,
        )
    });
    let archive_status = archive_page_status(
        archive,
        county.is_some(),
        dossier_fetch
            .as_deref()
            .is_some_and(|fetch| matches!(fetch, DossierFetchState::Failed(_))),
    );
    let archive_detail: &str = match archive {
        Some(read) => crate::dossier::availability_label(read),
        None => &archive_status,
    };
    let lens = map_soil::read(&ui.lens, installed, organizer.as_deref(), state.viewed_tick);
    let turn = observer_controls::turn_presentation(&state);
    for (kind, mut text) in &mut texts {
        if matches!(kind, ObserverText::EvidenceDetails) {
            if !ui.evidence_open {
                text.0.clear();
                continue;
            }
            if !(frame.is_changed() || state.is_changed() || ui.is_changed()) {
                continue;
            }
        }
        let value = match kind {
            ObserverText::Clock => turn.period.clone(),
            ObserverText::CampaignMeans => continue,
            ObserverText::Identity if state.organizer_enabled => String::new(),
            ObserverText::Identity => format!("{} | {}", position.perspective().label(), archive_status),
            ObserverText::Status => status_with_organizer_message(&turn.status, organizer.as_deref(), &state),
            ObserverText::Legend => match &ui.lens {
                MapLens::Money | MapLens::Relationships | MapLens::Readiness => String::new(),
                MapLens::Workforce(_) | MapLens::Qcew(_) | MapLens::Soil => format!("0..{} {}", lens.maximum().map_or_else(|| "-".into(), grouped), lens.unit),
                MapLens::Material {..} => lens.good_label.as_ref().map_or_else(|| "Material unavailable".into(), |good|format!("{good} ({})", lens.unit)),
            },
            ObserverText::County => county.as_ref().map_or_else(|| "Select a county".into(), |county| county.name.to_owned()),
            ObserverText::Measures if matches!(ui.lens, MapLens::Money) => "Inspect settled payments or recorded labor transfers for the viewed period.".into(),
            ObserverText::Measures if matches!(ui.lens, MapLens::Readiness) => "Agitation readiness is read by H3 cell, not by county. Point at a hexagon or click it; the map legend reads it.".into(),
            ObserverText::Measures if matches!(ui.lens, MapLens::Relationships) => "Choose an economic lens to inspect exact county readings.".into(),
            ObserverText::Measures => county.as_ref().map_or_else(|| "Select a county to inspect this lens.".into(), |county| format!("{}\n{}", lens.label, format_lens_reading(lens.county(county.fips), &lens.unit))),
            ObserverText::Hover if position.workspace() != Some(Workspace::Map) => String::new(),
            ObserverText::Hover if matches!(ui.lens, MapLens::Money | MapLens::Relationships | MapLens::Readiness) => hovered.0.and_then(|index| atlas.county(index)).map_or_else(String::new, |county| county.name.to_owned()),
            ObserverText::Hover => hovered.0.and_then(|index| atlas.county(index)).map_or_else(String::new, |county| format!("{}\n{}\n{}", county.name, lens.label, format_lens_reading(lens.county(county.fips), &lens.unit))),
            ObserverText::Evidence => format!("Viewing period {} / Archive processed through {}\n{}", state.viewed_tick, state.archive_verified_tick, archive_detail),
            ObserverText::EvidenceDetails => installed.map_or_else(String::new, |snapshot| {
                let mut evidence = format!("CAMPAIGN\n{}\n\nCOMMITTED EVIDENCE / PERIOD {}\n{}\n\nWORLD IDENTITY\n{}", wrapped_identity(&snapshot.campaign_id), snapshot.resolve_tick, wrapped_identity(snapshot.tick_content_hash.as_deref().unwrap_or(&snapshot.foundation_digest)), snapshot.nominal_world_hash.as_deref().map_or_else(|| "Unavailable in this observation".to_owned(), wrapped_identity));
                match frame.1.as_ref() {
                    Some(Ok(Some(digest))) => { let _ = write!(evidence, "\n\nPRODUCTION OBSERVATION\n{}", wrapped_identity(&digest.to_hex())); }
                    Some(Ok(None)) => {}
                    Some(Err(_)) => evidence.push_str("\n\nPRODUCTION OBSERVATION INVALID\nProduction evidence could not be authenticated."),
                    None => evidence.push_str("\n\nPRODUCTION OBSERVATION UNAVAILABLE\nProduction evidence has not been authenticated."),
                }
                evidence
            }),
            ObserverText::Source => lens_source(&ui.lens, &lens),
            ObserverText::Developments => world_developments(installed, county.as_ref().map(|county| county.fips), organizer.as_deref(), &state),
            ObserverText::Production => installed.and_then(|snapshot| snapshot.production.as_ref())
                .map_or_else(|| {
                    let missing = "We have no reading of what is made and traded here.";
                    if position.perspective() == Perspective::PlayerKnowledge { format!("{missing} {}", crate::observer_controls::FULL_VIEW_KEY) } else { missing.into() }
                }, |production|
                    county_circuit_intro(production, county.as_ref().map(|county| county.fips))),
        };
        text.set_if_neq(Text::new(value));
    }
    for mut visibility in &mut inspectors {
        visibility.set_if_neq(inspector_visibility(position.snapshot()));
    }
}

fn paint_menu_pages(
    position: Navigation,
    mut menus: Query<&mut Visibility, With<ObserverMenu>>,
    mut sections: Query<(&MenuSection, &mut Node)>,
    mut heading: Query<&mut Text, With<MenuHeading>>,
) {
    let presentation = menu_presentation(position.snapshot());
    for mut visibility in &mut menus {
        visibility.set_if_neq(presentation.root);
    }
    for (section, mut node) in &mut sections {
        let display = if Some(section.0) == presentation.column {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for mut text in &mut heading {
        text.set_if_neq(Text::new(presentation.caption));
    }
}

fn paint_circuit_navigation(
    session: Res<ObserverSession>,
    controls: Query<&Children, With<CircuitNavigation>>,
    mut labels: Query<&mut Text>,
) {
    let caption = if session.organizer_enabled {
        "Evidence [P]"
    } else {
        "Circuit [P]"
    };
    for children in &controls {
        for child in children {
            if let Ok(mut text) = labels.get_mut(*child) {
                text.set_if_neq(Text::new(caption));
            }
        }
    }
}

/// Preserve the world beneath the UI camera across views.
pub(crate) fn clear_ui_camera(mut cameras: Query<&mut Camera, With<ObserverUiCamera>>) {
    for mut camera in &mut cameras {
        if !matches!(camera.clear_color, ClearColorConfig::None) {
            camera.clear_color = ClearColorConfig::None;
        }
    }
}

pub(crate) fn install_ui_camera_clear(app: &mut App) {
    app.add_systems(PostUpdate, clear_ui_camera);
}

fn inspector_visibility(at: NavigationSnapshot) -> Visibility {
    // A menu, a cover or the comparison page is in front of every position but the live world.
    if at.place() != Some(Place::MAP) || !at.world_live() {
        Visibility::Hidden
    } else {
        Visibility::Visible
    }
}

fn show_observer_chrome(
    view: Navigation,
    session: Option<Res<ObserverSession>>,
    mut chrome: Query<(&ObserverChrome, &mut Node)>,
) {
    if !view.is_changed() && !session.as_ref().is_some_and(DetectChanges::is_changed) {
        return;
    }
    // Outside a game the chrome is that of the workspace the campaign opens in.
    let scene = view.scene(session.is_some_and(|session| session.organizer_enabled));
    for (region, mut node) in &mut chrome {
        let display = if region.organizer == (scene == Workspace::Organizer) {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

/// The position with the session, for a system that lays out the scene.
#[derive(SystemParam)]
struct SceneView<'w> {
    position: Navigation<'w>,
    session: Option<Res<'w, ObserverSession>>,
}

impl SceneView<'_> {
    /// The workspace whose scene shows: outside a game, the one the campaign opens in.
    fn scene(&self) -> Workspace {
        self.position.scene(
            self.session
                .as_ref()
                .is_some_and(|session| session.organizer_enabled),
        )
    }
}

fn fit_viewport(
    view: SceneView,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut scale: ResMut<UiScale>,
    ui: Res<ObserverUiState>,
    mut viewport: ResMut<ObserverViewport>,
    mut regions: Query<(&ObserverRegion, &mut Node)>,
    organizer_scene: Query<(&ComputedNode, &UiGlobalTransform), With<OrganizerSceneRegion>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let scene = view.scene();
    // Use logical window dimensions so platform DPI is not counted twice.
    // Keep the compact layout intact and enlarge the whole interface at Full HD.
    let fitted = (window.width() / 1366.0)
        .min(window.height() / 768.0)
        .clamp(1.0, 1.25);
    let next_scale = fitted * if ui.larger_interface { 1.15 } else { 1.0 };
    if scale.0.to_bits() != next_scale.to_bits() {
        scale.0 = next_scale;
    }
    let history = if view.position.shows_history() {
        HistoryDrawerState::Open
    } else {
        HistoryDrawerState::Closed
    };
    let layout = ObserverLayout::new(Vec2::new(window.width(), window.height()), scale.0, history);
    // Camera fitting and navigation use the same measured region left by the
    // organizer papers, including comparisons that grow with Larger text.
    let scene_rect = organizer_scene.single().ok().and_then(|(node, transform)| {
        (node.size().min_element() > 0.0).then(|| {
            let center = transform.affine().translation;
            Rect::from_center_size(
                center / window.scale_factor(),
                node.size() / window.scale_factor(),
            )
        })
    });
    for (region, mut node) in &mut regions {
        let rect = if scene == Workspace::Organizer && matches!(region, ObserverRegion::History) {
            scene_rect.map_or(layout.world, |rect| {
                Rect::from_corners(rect.min / scale.0, rect.max / scale.0)
            })
        } else {
            layout.region(*region)
        };
        let (left, top, width, height) = (
            px(rect.min.x),
            px(rect.min.y),
            px(rect.width()),
            px(rect.height()),
        );
        if node.left != left || node.top != top || node.width != width || node.height != height {
            node.left = left;
            node.top = top;
            node.width = width;
            node.height = height;
        }
    }
    let world = match scene {
        Workspace::Classes | Workspace::Circulation | Workspace::Market => {
            layout.classes_scene(history)
        }
        _ => layout.world,
    };
    let rect = if scene == Workspace::Organizer {
        scene_rect.unwrap_or_else(|| Rect::from_corners(world.min * scale.0, world.max * scale.0))
    } else {
        Rect::from_corners(world.min * scale.0, world.max * scale.0)
    };
    if viewport.0 != Some(rect) {
        viewport.0 = Some(rect);
    }
}

fn reconcile_lens(
    frame: Res<ObserverFrame>,
    session: Res<ObserverSession>,
    mut ui: ResMut<ObserverUiState>,
    mut previous_scope: Local<
        Option<(babylon_persistence::identity::CampaignId, Perspective, bool)>,
    >,
) {
    let scope = (
        session.campaign,
        session.context().perspective,
        session.organizer_enabled,
    );
    let changed = previous_scope.as_ref() != Some(&scope);
    if !(changed || frame.is_changed() || session.is_changed() || ui.is_changed()) {
        return;
    }
    let mut lens = if changed && session.context().perspective == Perspective::FullObserver {
        MapLens::Money
    } else if changed && ui.lens == MapLens::Money {
        MapLens::Relationships
    } else {
        ui.lens.clone()
    };
    lens.reconcile(
        frame.for_session(&session),
        if changed {
            ScopeTransition::Changed
        } else {
            ScopeTransition::Unchanged
        },
    );
    if ui.lens != lens {
        ui.lens = lens;
    }
    if changed {
        *previous_scope = Some(scope);
    }
}

pub struct ObserverShellPlugin;
impl Plugin for ObserverShellPlugin {
    fn build(&self, app: &mut App) {
        install_ui_camera_clear(app);
        app.add_plugins(crate::observer_warning::ObserverWarningPlugin)
            .add_plugins(crate::observer_title::ObserverTitlePlugin)
            .init_resource::<ObserverFrame>()
            .init_resource::<ObserverUiState>()
            .init_resource::<ObserverViewport>()
            .init_resource::<ObserverFeedback>()
            .init_resource::<ObserverKeyboardClaim>()
            .add_message::<ObserverCommand>()
            .add_systems(Startup, spawn_shell.after(crate::map::load_county_atlas))
            .add_systems(PostUpdate, apply_fonts.before(UiSystems::Content))
            .add_systems(
                Update,
                paint_economic_readings.in_set(crate::observer_io::ObserverSet::Paint),
            )
            .add_systems(
                Update,
                (pointer_buttons, keyboard, scroll_input, expire_feedback)
                    .in_set(crate::observer_io::ObserverSet::Input),
            )
            .add_observer(scroll_panel)
            .add_observer(keyboard_button)
            .add_systems(
                PreUpdate,
                (sync_focus_policy, sync_focus_targets)
                    .in_set(ObserverFocusSystems::Eligibility)
                    .run_if(resource_exists::<ObserverFocusPolicy>),
            )
            .add_systems(
                Update,
                (reconcile_lens, fit_viewport)
                    .after(crate::observer_io::ObserverSet::Install)
                    .before(crate::observer_io::ObserverSet::Paint),
            )
            .add_systems(
                Update,
                (
                    repaint,
                    paint_pending_status.after(repaint),
                    paint_menu_pages,
                    trail::paint,
                    holding::paint,
                    paint_buttons,
                    paint_view_controls,
                    show_observer_chrome,
                    paint_circuit_navigation,
                )
                    .in_set(crate::observer_io::ObserverSet::Paint),
            );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::MenuColumn::{Campaigns, SavedGames, Settings};
    use crate::navigation::support;
    use crate::navigation::{Launch, MapRail, NavigationSnapshot, Place, PopoverKind, TitleMenu};
    use bevy::ecs::system::RunSystemOnce as _;
    use bevy::prelude::Visibility::{Hidden, Visible};
    pub(crate) fn focus_clock(app: &mut App) -> Entity {
        let world = app.world_mut();
        let entity = world
            .query::<(Entity, &ObserverText)>()
            .iter(world)
            .find_map(|(entity, text)| matches!(text, ObserverText::Clock).then_some(entity))
            .expect("actual period reading");
        crate::observer_focus::install_outline_fixture(app, entity);
        entity
    }

    pub(crate) fn resource_header_status(app: &mut App) -> Entity {
        let world = app.world_mut();
        world
            .query::<(Entity, &ObserverText)>()
            .iter(world)
            .find_map(|(entity, kind)| matches!(kind, ObserverText::Status).then_some(entity))
            .expect("the actual shared header includes the complete period status")
    }

    pub(crate) fn install_resource_header_fixture(app: &mut App, viewport: UVec2) -> Entity {
        app.insert_resource(
            CountyAtlas::parse(include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../assets/map/county_atlas.bin"
            )))
            .expect("captured county atlas"),
        )
        .init_resource::<ObserverFrame>()
        .init_resource::<SelectedCounty>()
        .init_resource::<HoveredCounty>()
        .init_resource::<ObserverViewport>()
        .add_systems(
            Update,
            (fit_viewport, repaint, show_observer_chrome).chain(),
        );
        app.world_mut().spawn((
            Window {
                resolution: (viewport.x, viewport.y).into(),
                ..default()
            },
            PrimaryWindow,
        ));
        app.world_mut()
            .run_system_once(|mut commands: Commands| spawn_hud(&mut commands))
            .expect("actual shared header");
        let world = app.world_mut();
        world
            .query::<(Entity, &ObserverText)>()
            .iter(world)
            .find_map(|(entity, kind)| {
                matches!(kind, ObserverText::CampaignMeans).then_some(entity)
            })
            .expect("shared resource reading exists in World and Evidence chrome")
    }

    pub(crate) fn install_world_report_fixture(app: &mut App, viewport: UVec2) {
        install_resource_header_fixture(app, viewport);
        app.world_mut()
            .run_system_once(|mut commands: Commands| spawn_inspector(&mut commands))
            .expect("actual World county inspector");
    }

    fn world_notice_fixture() -> (App, Entity) {
        use babylon_persistence::runtime_session::RuntimeSessionRequest;
        let (mut client, mut session, request, mut snapshot) =
            crate::organizer::tests::status_fixture();
        snapshot.city_pd_encounters[0].resolve_period = 3;
        let RuntimeSessionRequest::OrganizerStatus { request_id, .. } = request else {
            panic!("status fixture");
        };
        session.playing = true;
        client
            .status(request_id, snapshot, &mut session)
            .expect("current admitted notice");
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(client)
            .insert_resource(session)
            .init_resource::<ObserverUiState>()
            .init_resource::<UiScale>();
        install_resource_header_fixture(&mut app, UVec2::new(1920, 1080));
        crate::navigation::support::place_at(&mut app, NavigationSnapshot::in_game());
        app.update();
        let status = {
            let world = app.world_mut();
            world
                .query::<(Entity, &ObserverText)>()
                .iter(world)
                .find_map(|(entity, kind)| matches!(kind, ObserverText::Status).then_some(entity))
                .expect("actual shared World status")
        };
        (app, status)
    }

    #[test]
    fn county_developments_use_only_current_disclosed_descriptions() {
        use babylon_persistence::production_observation::ProductionEvent;
        let mut production = crate::production::tests::snapshot();
        production.events = [
            (
                4,
                "a",
                "Cohort a: 7 of 8 planned batches; 70 kg steel produced.",
            ),
            (3, "a", "older material event"),
            (4, "hidden", "undisclosed workplace"),
            (5, "a", "future material event"),
            (4, "a", "second development"),
            (4, "a", "third development"),
            (4, "a", "fourth development"),
            (4, "a", "fifth development"),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (period, site, description))| ProductionEvent {
            id: index.to_string(),
            period,
            subject_site_ids: vec![site.into()],
            kind: "production".into(),
            description: description.into(),
            receipt_digest: "exact-digest".into(),
            delivery_evidence: None,
        })
        .collect();
        let mut snapshot = ObserverEconomySnapshot {
            campaign_id: Uuid::nil().to_string(),
            resolve_tick: 4,
            foundation_digest: "fixture".into(),
            tick_content_hash: None,
            nominal_world_hash: None,
            envelope_digest: None,
            visibility: ObserverVisibility::FullObserver,
            production: Some(production),
            counties: Vec::new(),
        };
        let text = county_developments(Some(&snapshot), "26163");
        assert!(
            text.contains("Cohort a: 7 of 8 planned batches; 70 kg steel produced."),
            "{text}"
        );
        assert!(text.ends_with(
            "\n• second development\n• third development\n• fourth development\nMore reported developments are available in History."
        ));
        for absent in [
            "fifth development",
            "older material",
            "undisclosed workplace",
            "future material",
            "exact-digest",
            "committed records",
        ] {
            assert!(!text.contains(absent), "{text}");
        }
        snapshot
            .production
            .as_mut()
            .expect("production")
            .events
            .clear();
        assert!(county_developments(Some(&snapshot), "26163")
            .contains("does not establish that nothing changed"));
        snapshot.production = None;
        assert!(county_developments(Some(&snapshot), "26163").contains("not disclosed"));
    }

    #[test]
    fn shared_world_status_shows_only_the_current_paused_organizer_notice() {
        let (mut app, status) = world_notice_fixture();
        assert!(
            app.world()
                .get::<Text>(status)
                .expect("status text")
                .0
                .contains("City PD"),
            "World must explain the development pause"
        );
        app.world_mut().resource_mut::<ObserverSession>().playing = true;
        app.update();
        assert!(
            !app.world()
                .get::<Text>(status)
                .expect("status text")
                .0
                .contains("City PD"),
            "resumed Play cannot retain a paused status"
        );
    }

    #[test]
    fn shared_world_status_keeps_ordinary_pause_without_foreign_or_stale_messages() {
        for case in [
            "history",
            "generation",
            "world_hash",
            "content_hash",
            "campaign",
            "perspective",
            "actor",
            "view_period",
        ] {
            let (mut app, status) = world_notice_fixture();
            match case {
                "actor" => {
                    app.world_mut()
                        .resource_mut::<OrganizerClient>()
                        .view
                        .as_mut()
                        .expect("current view")
                        .actor_id += 1;
                }
                "view_period" => {
                    app.world_mut()
                        .resource_mut::<OrganizerClient>()
                        .view
                        .as_mut()
                        .expect("current view")
                        .period = 2;
                }
                _ => {
                    let mut session = app.world_mut().resource_mut::<ObserverSession>();
                    match case {
                        "history" => session.inspect_tick(2),
                        "generation" => session.generation += 1,
                        "world_hash" => session.world_hash = Some("different world".into()),
                        "content_hash" => session.content_hash = Some("different content".into()),
                        "campaign" => {
                            session.campaign = babylon_persistence::identity::CampaignId::from_uuid(
                                Uuid::from_u128(999),
                            );
                        }
                        "perspective" => session.set_perspective(Perspective::PlayerKnowledge),
                        _ => unreachable!(),
                    }
                }
            }
            app.update();
            let text = &app.world().get::<Text>(status).expect("status text").0;
            assert!(!text.contains("City PD"), "{case}: {text}");
            assert!(
                !text.is_empty(),
                "ordinary paused/loading status survives {case}"
            );
            assert!(!app.world().resource::<ObserverSession>().playing);
        }
    }

    pub(crate) fn install_pending_paint_fixture(app: &mut App) -> (Entity, Entity, Entity) {
        let status = app
            .world_mut()
            .spawn((Node::default(), ObserverText::Status, Text::new("")))
            .id();
        let reading = app
            .world_mut()
            .spawn((Node::default(), ObserverText::Production, Text::new("")))
            .id();
        let measures = app
            .world_mut()
            .spawn((Node::default(), ObserverText::Measures, Text::new("")))
            .id();
        app.init_resource::<HoveredCounty>()
            .init_resource::<ObserverFrame>()
            .init_resource::<OperationProgress>()
            .add_systems(
                Update,
                (
                    crate::observer_progress::track,
                    repaint,
                    paint_pending_status,
                )
                    .chain()
                    .in_set(crate::observer_io::ObserverSet::Paint),
            );
        (status, reading, measures)
    }

    use super::*;
    use crate::observer_focus::ObserverFocusPlugin;
    use bevy::input_focus::FocusCause;

    #[test]
    fn the_bar_offers_the_class_graph_by_a_button_that_names_its_key() {
        let campaign = babylon_persistence::identity::CampaignId::from_uuid(Uuid::nil());
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(ObserverSession::new(campaign))
            .add_systems(Startup, |mut commands: Commands| spawn_hud(&mut commands));
        app.update();
        let world = app.world_mut();
        let buttons: Vec<Entity> = world
            .query::<(Entity, &ObserverButton)>()
            .iter(world)
            .filter(|(_, button)| button.command == ObserverCommand::Classes)
            .map(|(entity, _)| entity)
            .collect();
        assert_eq!(buttons.len(), 1, "one entry to the class graph in the bar");
        let world = app.world();
        let labels: Vec<&str> = world
            .get::<Children>(buttons[0])
            .expect("the button holds its caption")
            .iter()
            .filter_map(|child| world.get::<Text>(child))
            .map(|text| text.0.as_str())
            .collect();
        assert_eq!(labels, [crate::classes::OPEN_LABEL]);
    }

    #[test]
    fn circuit_navigation_names_the_actual_organizer_destination() {
        let campaign = babylon_persistence::identity::CampaignId::from_uuid(Uuid::nil());
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
        ))
        .insert_resource(ObserverSession::new(campaign))
        .add_systems(Startup, |mut commands: Commands| spawn_hud(&mut commands))
        .add_systems(Update, paint_circuit_navigation);
        app.update();
        assert!(app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .any(|text| text.0 == "Circuit [P]"));
        app.world_mut()
            .resource_mut::<ObserverSession>()
            .organizer_enabled = true;
        app.update();
        let world = app.world_mut();
        let labels: Vec<_> = world
            .query::<&Text>()
            .iter(world)
            .filter(|text| text.0 == "Circuit [P]" || text.0 == "Evidence [P]")
            .map(|text| text.0.clone())
            .collect();
        assert_eq!(labels, ["Evidence [P]"]);
    }
    use crate::navigation::Workspace;
    use crate::observer::SessionPhase;
    use crate::observer_progress::OperationProgress;
    use crate::visual_assets::ObserverFonts;
    use babylon_persistence::observer_reader::ObserverVisibility;
    use bevy::asset::AssetPlugin;
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
    use bevy::input::{ButtonState, InputPlugin};
    use bevy::input_focus::InputFocus;
    use bevy::ui::UiSystems;
    use uuid::Uuid;

    #[test]
    fn the_chrome_behind_the_comparison_page_is_that_of_the_campaigns_workspace() {
        for organizer in [false, true] {
            let mut app = App::new();
            let mut session = support::continuable_session();
            session.organizer_enabled = organizer;
            app.insert_resource(session)
                .add_systems(Update, show_observer_chrome);
            let map = app
                .world_mut()
                .spawn((Node::default(), ObserverChrome { organizer: false }))
                .id();
            let board = app
                .world_mut()
                .spawn((Node::default(), ObserverChrome { organizer: true }))
                .id();
            support::place_at(
                &mut app,
                NavigationSnapshot::title(TitleMenu::Comparison, Launch::Idle),
            );
            app.update();
            let shown = |app: &App, entity| {
                app.world()
                    .get::<Node>(entity)
                    .expect("the chrome node")
                    .display
                    == Display::Flex
            };
            assert_eq!(shown(&app, map), !organizer, "the map's chrome");
            assert_eq!(shown(&app, board), organizer, "the organizer's chrome");
        }
    }

    #[test]
    fn interface_scale_follows_window_resize_for_readable_full_hd() {
        let mut app = App::new();
        app.init_resource::<ObserverUiState>()
            .init_resource::<ObserverViewport>()
            .init_resource::<UiScale>()
            .add_systems(Update, fit_viewport);
        support::open(&mut app, Place::MAP);
        let window = app
            .world_mut()
            .spawn((
                Window {
                    resolution: (1366, 768).into(),
                    ..default()
                },
                PrimaryWindow,
            ))
            .id();
        app.update();
        assert_eq!(
            app.world().resource::<UiScale>().0.to_bits(),
            1.0_f32.to_bits()
        );

        app.world_mut()
            .get_mut::<Window>(window)
            .expect("the fixture world holds the addressed component")
            .resolution
            .set(1920.0, 1080.0);
        app.update();
        assert_eq!(
            app.world().resource::<UiScale>().0.to_bits(),
            1.25_f32.to_bits(),
            "Full HD must enlarge the complete interface, including text and hit targets"
        );

        app.world_mut()
            .resource_mut::<ObserverUiState>()
            .larger_interface = true;
        app.update();
        assert_eq!(
            app.world().resource::<UiScale>().0.to_bits(),
            1.4375_f32.to_bits()
        );

        app.world_mut()
            .get_mut::<Window>(window)
            .expect("the fixture world holds the addressed component")
            .resolution
            .set(1366.0, 768.0);
        app.update();
        assert_eq!(
            app.world().resource::<UiScale>().0.to_bits(),
            1.15_f32.to_bits()
        );
        app.world_mut()
            .resource_mut::<ObserverUiState>()
            .larger_interface = false;
        app.update();
        assert_eq!(
            app.world().resource::<UiScale>().0.to_bits(),
            1.0_f32.to_bits()
        );
    }

    #[test]
    fn explicit_font_roles_use_distinct_native_faces_and_preserve_exact_mono() {
        let handles = Assets::<Font>::default();
        let fonts = ObserverFonts {
            body: handles.reserve_handle(),
            display: handles.reserve_handle(),
            script: handles.reserve_handle(),
        };
        let mut app = App::new();
        app.insert_resource(fonts.clone())
            .add_systems(PostUpdate, apply_fonts.before(UiSystems::Content));
        let body = app
            .world_mut()
            .spawn((TextFont::default(), ObserverFontRole::Body))
            .id();
        let display = app
            .world_mut()
            .spawn((TextFont::default(), ObserverFontRole::Display))
            .id();
        let exact = app
            .world_mut()
            .spawn((
                TextFont {
                    weight: FontWeight::BOLD,
                    ..default()
                },
                ObserverFontRole::Exact,
            ))
            .id();
        app.update();
        assert_eq!(
            app.world()
                .get::<TextFont>(body)
                .expect("the fixture world holds the addressed component")
                .font,
            FontSource::Handle(fonts.body)
        );
        assert_eq!(
            app.world()
                .get::<TextFont>(display)
                .expect("the fixture world holds the addressed component")
                .font,
            FontSource::Handle(fonts.display)
        );
        assert_eq!(
            app.world()
                .get::<TextFont>(display)
                .expect("the fixture world holds the addressed component")
                .weight,
            FontWeight::SEMIBOLD
        );
        assert_eq!(
            app.world()
                .get::<TextFont>(exact)
                .expect("the fixture world holds the addressed component")
                .font,
            FontSource::Handle(Handle::<Font>::default())
        );
        assert_eq!(
            app.world()
                .get::<TextFont>(exact)
                .expect("the fixture world holds the addressed component")
                .weight,
            FontWeight::BOLD,
            "choosing an exact-value face must preserve evidence emphasis"
        );
    }

    #[test]
    fn economic_readings_start_collapsed_and_reveal_without_rebuilding_subject() {
        let mut app = App::new();
        app.init_resource::<ObserverUiState>()
            .add_systems(Startup, |mut commands: Commands| {
                spawn_inspector(&mut commands);
            })
            .add_systems(Update, paint_economic_readings);
        app.update();
        let world = app.world_mut();
        let subject = world
            .query_filtered::<Entity, With<ObserverInspector>>()
            .single(world)
            .expect("the fixture holds exactly one matching row");
        let readings = world
            .query_filtered::<Entity, With<EconomicReadings>>()
            .single(world)
            .expect("the fixture holds exactly one matching row");
        assert!(matches!(
            world.get::<ObserverRegion>(subject),
            Some(ObserverRegion::Context)
        ));
        assert_eq!(
            world
                .get::<Node>(subject)
                .expect("the fixture world holds the addressed component")
                .flex_direction,
            FlexDirection::Column
        );
        assert_eq!(
            world
                .get::<Node>(readings)
                .expect("the fixture world holds the addressed component")
                .display,
            Display::None
        );
        world
            .resource_mut::<ObserverUiState>()
            .economic_details_open = true;
        app.update();
        assert_eq!(
            app.world()
                .get::<Node>(readings)
                .expect("the fixture world holds the addressed component")
                .display,
            Display::Flex
        );
        app.world_mut()
            .resource_mut::<ObserverUiState>()
            .economic_details_open = false;
        app.update();
        assert_eq!(
            app.world()
                .get::<Node>(readings)
                .expect("the fixture world holds the addressed component")
                .display,
            Display::None
        );
        assert!(app.world().get::<ObserverInspector>(subject).is_some());
    }

    #[test]
    fn selected_context_controls_yield_to_history_archive_and_warning() {
        let session = ObserverSession::new(babylon_persistence::identity::CampaignId::from_uuid(
            Uuid::from_u128(1),
        ));
        for yielding in 0..3 {
            let at = match yielding {
                0 => NavigationSnapshot::warning(),
                1 => NavigationSnapshot::in_game_at(Place::Map(MapRail::Dossier)),
                _ => NavigationSnapshot::in_game_at(Place::Map(MapRail::History)),
            };
            let ui = ObserverUiState::default();
            assert_eq!(inspector_visibility(at), Visibility::Hidden);
            assert!(!button_visible(
                ObserverButton {
                    command: ObserverCommand::EconomicDetails,
                    in_menu: false
                },
                at,
                &ui,
                &session,
                Some(Workspace::Map),
                Visibility::Hidden
            ));
            assert!(!button_visible(
                ObserverButton {
                    command: ObserverCommand::Archive,
                    in_menu: false
                },
                at,
                &ui,
                &session,
                Some(Workspace::Map),
                Visibility::Hidden
            ));
        }
    }

    #[test]
    fn archive_hud_certifies_only_the_scoped_ready_page() {
        use babylon_persistence::archive_revision::{
            ArchiveChangePage, ArchiveDossierPage, ArchiveDossierPending, ArchiveDossierRead,
            ArchiveDossierState, ArchiveDossierUnavailable, ArchiveReadScope,
        };
        use babylon_persistence::identity::CampaignId;
        use babylon_persistence::{ArchivePageRef, ArchiveSubjectKind};

        let campaign = CampaignId::from_uuid(Uuid::from_u128(1));
        let scope = ArchiveReadScope::committed(campaign, 3, [3; 32])
            .expect("the fixture observation carries the committed value");
        let mut read = ArchiveDossierRead {
            scope,
            subject: ArchivePageRef::try_new(ArchiveSubjectKind::County, "26163".into())
                .expect("the authored fixture satisfies the constructor invariants"),
            durable_tick: 16,
            processed_tick: 16,
            state: ArchiveDossierState::Pending {
                page: None,
                reason: ArchiveDossierPending::ReceiptProcessing,
            },
        };
        assert_eq!(
            archive_page_status(Some(&read), true, false),
            "Archive pending"
        );
        read.state =
            ArchiveDossierState::Unavailable(ArchiveDossierUnavailable::PageNotMaterialized);
        assert_eq!(
            archive_page_status(Some(&read), true, false),
            "Archive unavailable"
        );
        read.state = ArchiveDossierState::Ready {
            verified_through_tick: 3,
            page: ArchiveDossierPage {
                revision_id: [1; 32],
                effective_tick: 1,
                content_source: ArchiveReadScope::committed(campaign, 1, [1; 32])
                    .expect("the fixture observation carries the committed value"),
                title: "Wayne County".into(),
                question: "What changed?".into(),
                signals: Vec::new(),
                markdown: String::new(),
                content_sha256: [0; 32],
                citations: Vec::new(),
                atoms: Vec::new(),
                links: Vec::new(),
                changes: ArchiveChangePage {
                    coverage_from_tick: 0,
                    changes: Vec::new(),
                    next_cursor: None,
                },
            },
        };
        assert_eq!(
            archive_page_status(Some(&read), true, false),
            "Archive verified for period 3"
        );
        assert_eq!(
            archive_page_status(None, true, false),
            "Archive awaiting page"
        );
        assert_eq!(archive_page_status(None, true, true), "Archive read failed");
    }

    fn focused_shell(menu: bool, command: ObserverCommand) -> (App, Entity, Entity) {
        use crate::observer_io::ObserverSet;
        let mut session = ObserverSession::new(
            babylon_persistence::identity::CampaignId::from_uuid(Uuid::from_u128(1)),
        );
        session.phase = SessionPhase::Ready;
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            InputPlugin,
            ObserverFocusPlugin,
            crate::campaign_browser::CampaignBrowserPlugin,
            crate::navigation::NavigationPlugin,
        ))
        .insert_resource(session)
        .insert_resource(
            CountyAtlas::parse(include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../assets/map/county_atlas.bin"
            )))
            .expect("the authored literal parses as the declared type"),
        )
        .init_resource::<ObserverUiState>()
        .init_resource::<ObserverFrame>()
        .init_resource::<SelectedCounty>()
        .add_message::<ObserverCommand>()
        .configure_sets(Update, ObserverSet::Install.run_if(|| false))
        .configure_sets(Update, ObserverSet::Paint.run_if(|| false))
        .add_systems(
            PreUpdate,
            (sync_focus_policy, sync_focus_targets).in_set(ObserverFocusSystems::Eligibility),
        )
        .add_systems(
            Update,
            (keyboard, pointer_buttons).in_set(ObserverSet::Input),
        )
        .add_observer(keyboard_button);
        // The campaign browser reads the state tree: the saved games show with the menu, and the
        // live world carries the time drawer without it.
        crate::navigation::support::place_at(
            &mut app,
            if menu {
                NavigationSnapshot::title(TitleMenu::SavedGames, Launch::Idle)
            } else {
                NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls)
            },
        );
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        let root = app
            .world_mut()
            .spawn((
                Node::default(),
                if menu {
                    TabGroup::modal()
                } else {
                    TabGroup::new(0)
                },
            ))
            .id();
        if menu {
            app.world_mut().entity_mut(root).insert(ObserverMenu);
        }
        let target = app
            .world_mut()
            .spawn((
                ui::pressable(),
                Node::default(),
                ObserverButton {
                    command,
                    in_menu: menu,
                },
                ObserverFocusTarget::action(None),
            ))
            .id();
        app.world_mut().entity_mut(root).add_child(target);
        app.update();
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(target, FocusCause::Navigated);
        (app, window, target)
    }

    fn focus_key(app: &mut App, window: Entity, key_code: KeyCode) {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window,
        });
        app.update();
    }

    #[test]
    fn focused_menu_enter_does_not_also_open_a_saved_campaign_or_advance() {
        let (mut app, window, target) = focused_shell(true, ObserverCommand::ReopenCampaign);
        assert!(
            app.world()
                .get::<ObserverFocusTarget>(target)
                .expect("the fixture world holds the addressed component")
                .available
        );
        focus_key(&mut app, window, KeyCode::Enter);
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .drain()
                .collect::<Vec<_>>(),
            [ObserverCommand::ReopenCampaign]
        );
        assert!(app
            .world()
            .resource::<Messages<crate::campaign_browser::CampaignBrowserCommand>>()
            .is_empty());
        assert_eq!(app.world().resource::<ObserverSession>().durable_tick, 0);
    }

    #[test]
    fn focused_drawer_space_only_activates_its_control() {
        let command = ObserverCommand::Disclosure(PopoverKind::TimeControls);
        let (mut app, window, _) = focused_shell(false, command);
        focus_key(&mut app, window, KeyCode::Space);
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .drain()
                .collect::<Vec<_>>(),
            [command]
        );
        assert!(!app.world().resource::<ObserverSession>().playing);
    }

    #[test]
    fn the_classes_button_asks_for_the_workspace_by_pointer_and_keyboard() {
        let (mut app, window, target) = focused_shell(false, ObserverCommand::Classes);
        crate::navigation::support::put_at(&mut app, NavigationSnapshot::in_game());
        app.update();
        assert!(
            app.world()
                .get::<ObserverFocusTarget>(target)
                .expect("the fixture world holds the addressed component")
                .available
        );
        let drain = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .drain()
                .collect::<Vec<_>>()
        };
        drain(&mut app);
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(target, FocusCause::Navigated);
        focus_key(&mut app, window, KeyCode::Enter);
        assert_eq!(drain(&mut app), [ObserverCommand::Classes]);
        app.world_mut()
            .entity_mut(target)
            .insert(Interaction::Pressed);
        app.update();
        assert_eq!(drain(&mut app), [ObserverCommand::Classes]);
    }

    #[test]
    fn a_focused_button_keeps_enter_and_leaves_the_view_key_to_the_world() {
        let (mut app, window, target) = focused_shell(false, ObserverCommand::Classes);
        let drain = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .drain()
                .collect::<Vec<_>>()
        };
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(target, FocusCause::Navigated);
        focus_key(&mut app, window, KeyCode::KeyK);
        assert_eq!(drain(&mut app), [ObserverCommand::Perspective]);
        focus_key(&mut app, window, KeyCode::Enter);
        assert_eq!(drain(&mut app), [ObserverCommand::Classes]);
    }

    #[test]
    fn dismissed_time_drawer_refuses_both_late_pointer_and_keyboard_requests() {
        let (mut app, _, target) = focused_shell(false, ObserverCommand::TogglePlay);
        crate::navigation::support::put_at(&mut app, NavigationSnapshot::in_game());
        app.world_mut().trigger(ObserverKeyboardActivate {
            entity: target,
            context: None,
        });
        app.world_mut()
            .entity_mut(target)
            .insert(Interaction::Pressed);
        app.update();
        assert!(app
            .world()
            .resource::<Messages<ObserverCommand>>()
            .is_empty());
        assert!(
            !app.world()
                .get::<ObserverFocusTarget>(target)
                .expect("the fixture world holds the addressed component")
                .available
        );
    }

    #[test]
    fn key_eight_asks_for_the_readiness_lens_and_its_control_names_the_key() {
        let mut app = App::new();
        app.add_message::<ObserverCommand>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(
                Update,
                |keys: Res<ButtonInput<KeyCode>>, mut commands: MessageWriter<ObserverCommand>| {
                    world_shortcuts(&keys, &ObserverKeyboardClaim::default(), &mut commands);
                },
            );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Digit8);
        app.update();
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .drain()
                .collect::<Vec<_>>(),
            [ObserverCommand::Readiness]
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Digit9);
        app.update();
        let pressed: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<ObserverCommand>>()
            .drain()
            .collect();
        assert!(pressed.contains(&ObserverCommand::Soil));
        assert_eq!(map_soil::KEY_LABEL, "Soil [9]");
        assert!(map_soil::help().contains("key 9"));
        assert_eq!(crate::observer_map3d::readiness::KEY_LABEL, "Readiness [8]");
        assert!(crate::observer_map3d::readiness::help().contains("key 8"));
        app.world_mut()
            .run_system_once(|mut commands: Commands| {
                commands
                    .spawn(Node::default())
                    .with_children(spawn_lens_controls);
            })
            .expect("the lens controls are spawned");
        let world = app.world_mut();
        assert!(world
            .query::<&ObserverButton>()
            .iter(world)
            .any(|button| button.command == ObserverCommand::Readiness));
        assert!(world
            .query::<&ObserverButton>()
            .iter(world)
            .any(|button| button.command == ObserverCommand::Soil));
    }

    #[test]
    fn historical_full_observer_map_keeps_the_lens_row_and_money_keyboard_dispatch() {
        let (mut app, window, _) = focused_shell(false, ObserverCommand::History);
        app.world_mut()
            .run_system_once(|mut commands: Commands| {
                spawn_footer(&mut commands);
                spawn_drawers(&mut commands);
            })
            .expect("the map controls are installed");
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.viewed_tick = 4;
        session.durable_tick = 5;
        let historical = crate::observer_io::tests::snapshot_with_event(&session, "delivery", 4);
        crate::navigation::support::put_at(&mut app, NavigationSnapshot::in_game());
        app.add_systems(Update, paint_view_controls);
        app.update();
        let row = app
            .world_mut()
            .query_filtered::<Entity, With<MapLensControls>>()
            .single(app.world())
            .expect("the map has one lens row");
        assert_eq!(
            app.world().get::<Node>(row).expect("lens row").display,
            Display::None
        );
        app.world_mut().resource_mut::<ObserverFrame>().0 = Some(historical);
        app.update();
        assert_eq!(
            app.world().get::<Node>(row).expect("lens row").display,
            Display::Flex
        );
        let money = app
            .world_mut()
            .query::<(Entity, &ObserverButton)>()
            .iter(app.world())
            .find_map(|(entity, button)| {
                (button.command == ObserverCommand::Money).then_some(entity)
            })
            .expect("the drawer offers Money");
        crate::navigation::support::put_at(
            &mut app,
            NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker),
        );
        app.update();
        app.update();
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(money, FocusCause::Navigated);
        focus_key(&mut app, window, KeyCode::Enter);
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .drain()
                .collect::<Vec<_>>(),
            [ObserverCommand::Money]
        );
        support::open_history(&mut app);
        app.update();
        assert_eq!(
            app.world().get::<Node>(row).expect("lens row").display,
            Display::None
        );
    }

    #[test]
    fn road_layer_controls_are_discoverable_and_keyboard_owned() {
        use bevy::input_focus::tab_navigation::TabIndex;
        let (mut app, window, _) = focused_shell(false, ObserverCommand::Relationships);
        app.world_mut()
            .run_system_once(|mut commands: Commands| spawn_drawers(&mut commands))
            .expect("the Bevy system completes one run");
        crate::navigation::support::put_at(
            &mut app,
            NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker),
        );
        // The minimal shell disables Paint. Run the real drawer painter so
        // focus admission sees the same displayed ancestry as the native UI.
        app.add_systems(Update, paint_view_controls);
        app.update();
        app.update(); // Register the newly displayed controls for Tab traversal.
        assert_eq!(
            app.world_mut()
                .query::<(&ControlDrawer, &Node)>()
                .iter(app.world())
                .find(|(drawer, _)| drawer.0 == PopoverKind::LensPicker)
                .expect("the fixture holds the searched element")
                .1
                .display,
            Display::Flex
        );
        let targets: Vec<_> = app
            .world_mut()
            .query::<(&Text, &ChildOf)>()
            .iter(app.world())
            .filter(|(text, _)| matches!(text.0.as_str(), "Selected paths" | "Captured roads"))
            .map(|(text, parent)| (text.0.clone(), parent.parent()))
            .collect();
        assert_eq!(
            targets.len(),
            2,
            "both World road layers must be discoverable in the actual drawer"
        );
        let target = targets
            .iter()
            .find(|(label, _)| label == "Captured roads")
            .expect("the fixture holds the searched element")
            .1;
        let command = app
            .world()
            .get::<ObserverButton>(target)
            .expect("the fixture world holds the addressed component")
            .command;
        assert!(app.world().get::<TabIndex>(target).is_some());
        assert!(
            app.world()
                .get::<ObserverFocusTarget>(target)
                .expect("the fixture world holds the addressed component")
                .available
        );
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(target, FocusCause::Navigated);
        focus_key(&mut app, window, KeyCode::Enter);
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .drain()
                .collect::<Vec<_>>(),
            [command]
        );
        assert_eq!(app.world().resource::<ObserverSession>().durable_tick, 0);
        crate::navigation::support::put_at(&mut app, NavigationSnapshot::in_game());
        app.world_mut().trigger(ObserverKeyboardActivate {
            entity: target,
            context: None,
        });
        app.update();
        assert!(app
            .world()
            .resource::<Messages<ObserverCommand>>()
            .is_empty());
        assert!(
            !app.world()
                .get::<ObserverFocusTarget>(target)
                .expect("the fixture world holds the addressed component")
                .available
        );
    }

    #[test]
    fn focused_control_arrows_preserve_selected_county() {
        let (mut app, window, _) = focused_shell(false, ObserverCommand::History);
        app.world_mut().resource_mut::<SelectedCounty>().0 = Some(0);
        focus_key(&mut app, window, KeyCode::ArrowRight);
        assert_eq!(app.world().resource::<SelectedCounty>().0, Some(0));
    }

    #[test]
    fn shell_startup_waits_for_the_map_atlas_before_selecting_detroit() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            ImagePlugin::default(),
            bevy::text::TextPlugin,
            bevy::render::texture::TexturePlugin,
            crate::visual_assets::VisualAssetsPlugin,
        ))
        .insert_resource(ObserverSession::new(
            babylon_persistence::identity::CampaignId::from_uuid(Uuid::nil()),
        ))
        .add_plugins((crate::map::MapPlugin, ObserverShellPlugin));
        app.finish();
        app.cleanup();
        app.world_mut().run_schedule(Startup);
        let atlas = app.world().resource::<CountyAtlas>();
        let selected = app.world().resource::<SelectedCounty>().0;
        assert_eq!(
            selected
                .and_then(|index| atlas.county(index))
                .map(|county| county.fips),
            Some("26163")
        );
    }

    #[test]
    fn shell_block_text_is_measured_at_readable_width_with_the_real_font() {
        let size = crate::test_support::measure_ui_text(block_label(
            "Current evidence and available actions remain visible.",
            16.0,
            Color::WHITE,
        ));
        assert!(
            size.x > 100.0 && size.y < 100.0,
            "actual text layout: {size:?}"
        );
    }

    #[test]
    fn ui_camera_preserves_world_under_organizer_and_overlays() {
        let mut app = App::new();
        app.add_systems(Update, clear_ui_camera);
        support::open(&mut app, Place::ORGANIZER);
        let camera = app
            .world_mut()
            .spawn((
                Camera {
                    clear_color: ClearColorConfig::Default,
                    ..default()
                },
                ObserverUiCamera,
            ))
            .id();
        app.update();
        assert!(matches!(
            app.world()
                .get::<Camera>(camera)
                .expect("camera")
                .clear_color,
            ClearColorConfig::None
        ));
        for view in [Some(Workspace::Map), Some(Workspace::Production)] {
            support::show(
                &mut app,
                Place::entering(view.expect("the case names a workspace")),
            );
            app.update();
            assert!(matches!(
                app.world()
                    .get::<Camera>(camera)
                    .expect("camera")
                    .clear_color,
                ClearColorConfig::None
            ));
        }
        support::show(&mut app, Place::entering(Workspace::Organizer));
        app.update();
        assert!(matches!(
            app.world()
                .get::<Camera>(camera)
                .expect("camera")
                .clear_color,
            ClearColorConfig::None
        ));
    }

    #[derive(Resource, Default)]
    struct ChangedButtonNodes(Vec<Entity>);

    fn button_paint_fixture() -> (App, [Entity; 3]) {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
        ))
        .init_resource::<ObserverUiState>()
        .insert_resource(ObserverSession::new(
            babylon_persistence::identity::CampaignId::from_uuid(Uuid::from_u128(1)),
        ))
        .init_resource::<ObserverFeedback>()
        .init_resource::<ChangedButtonNodes>()
        .add_systems(
            Update,
            (
                paint_buttons,
                |nodes: Query<Entity, Changed<Node>>, mut changed: ResMut<ChangedButtonNodes>| {
                    changed.0 = nodes.iter().collect();
                },
            )
                .chain(),
        );
        crate::navigation::support::place_at(&mut app, NavigationSnapshot::in_game());
        let buttons = [false, true].map(|previous| {
            app.world_mut()
                .spawn((
                    Interaction::None,
                    ObserverButton {
                        command: ObserverCommand::CycleGood(previous),
                        in_menu: false,
                    },
                    Block::new(ColorToken::Chrome3),
                    Node::default(),
                ))
                .id()
        });
        let hint = app
            .world_mut()
            .spawn((ControlHint, Text::default(), Node::default()))
            .id();
        (app, [buttons[0], buttons[1], hint])
    }

    #[test]
    fn unchanged_button_and_hint_visibility_does_not_invalidate_layout() {
        let (mut app, nodes) = button_paint_fixture();
        app.update();
        assert_eq!(app.world().resource::<ChangedButtonNodes>().0.len(), 3);
        app.update();
        assert_eq!(app.world().resource::<ChangedButtonNodes>().0.len(), 0);

        for (lens, message, display) in [
            (
                MapLens::Material {
                    kind: MaterialLensKind::OnHand,
                    good: None,
                },
                Some("Wait for the current period to finish."),
                Display::Flex,
            ),
            (MapLens::default(), None, Display::None),
        ] {
            app.world_mut().resource_mut::<ObserverUiState>().lens = lens;
            app.world_mut().resource_mut::<ObserverFeedback>().message = message;
            app.update();
            let changes = &app.world().resource::<ChangedButtonNodes>().0;
            assert_eq!(changes.len(), nodes.len());
            for node in nodes {
                assert!(changes.contains(&node));
                assert_eq!(
                    app.world()
                        .get::<Node>(node)
                        .expect("the fixture world holds the addressed component")
                        .display,
                    display
                );
            }
            app.update();
            assert_eq!(app.world().resource::<ChangedButtonNodes>().0.len(), 0);
        }

        // Updating a visible explanation changes its text without dirtying its layout node.
        app.world_mut().resource_mut::<ObserverFeedback>().message = Some("Loading period.");
        app.update();
        assert_eq!(app.world().resource::<ChangedButtonNodes>().0, [nodes[2]]);
        app.world_mut().resource_mut::<ObserverFeedback>().message = Some("Finishing period.");
        app.update();
        assert_eq!(app.world().resource::<ChangedButtonNodes>().0.len(), 0);
        assert_eq!(
            app.world()
                .get::<Text>(nodes[2])
                .expect("the fixture world holds the addressed component")
                .0,
            "Finishing period."
        );
    }

    #[test]
    fn menu_clicks_do_not_activate_world_controls_behind_it() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
        ))
        .init_resource::<ObserverFrame>()
        .insert_resource(ObserverSession::new(
            babylon_persistence::identity::CampaignId::from_uuid(Uuid::nil()),
        ))
        .init_resource::<ObserverUiState>()
        .init_resource::<ObserverKeyboardClaim>()
        .add_message::<ObserverCommand>()
        .add_systems(Update, pointer_buttons);
        // The campaigns page is where a menu button of the campaigns column is in scope.
        crate::navigation::support::place_at(
            &mut app,
            NavigationSnapshot::title(TitleMenu::Campaigns, Launch::Idle),
        );
        app.world_mut().spawn((
            Interaction::Pressed,
            ObserverButton {
                command: ObserverCommand::Step,
                in_menu: false,
            },
        ));
        let menu = app
            .world_mut()
            .spawn((
                Interaction::Pressed,
                ObserverButton {
                    command: ObserverCommand::Menu,
                    in_menu: true,
                },
            ))
            .id();
        app.update();
        let received: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<ObserverCommand>>()
            .drain()
            .collect();
        assert_eq!(received, [ObserverCommand::Menu]);
        crate::navigation::support::put_at(&mut app, NavigationSnapshot::in_game());
        app.world_mut()
            .entity_mut(menu)
            .insert(Interaction::Hovered);
        app.update();
        app.world_mut()
            .entity_mut(menu)
            .insert(Interaction::Pressed);
        app.update();
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .drain()
                .count(),
            0
        );
    }

    #[test]
    fn advanced_controls_start_collapsed_and_only_requested_drawer_is_visible() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
        ))
        .init_resource::<ObserverUiState>()
        .init_resource::<ObserverFrame>()
        .insert_resource(ObserverSession::new(
            babylon_persistence::identity::CampaignId::from_uuid(Uuid::from_u128(1)),
        ))
        .add_systems(Startup, |mut commands: Commands| {
            spawn_drawers(&mut commands);
            spawn_menu(&mut commands);
            spawn_footer(&mut commands);
        })
        .add_systems(Update, paint_view_controls);
        crate::navigation::support::place_at(&mut app, NavigationSnapshot::in_game());
        app.update();
        let world = app.world_mut();
        assert!(world
            .query_filtered::<&Node, With<ControlDrawer>>()
            .iter(world)
            .all(|node| node.display == Display::None));
        assert!(world
            .query_filtered::<&Node, With<VerificationDetails>>()
            .iter(world)
            .all(|node| node.display == Display::None));
        crate::navigation::support::put_at(
            &mut app,
            NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker),
        );
        app.update();
        let world = app.world_mut();
        for (drawer, node) in world.query::<(&ControlDrawer, &Node)>().iter(world) {
            assert_eq!(
                node.display == Display::Flex,
                drawer.0 == PopoverKind::LensPicker
            );
        }
        // A modal menu suppresses an open drawer and its buttons as one subtree: opening the
        // pause menu leaves the popover.
        crate::navigation::support::put_at(&mut app, NavigationSnapshot::pause_menu());
        app.update();
        let world = app.world_mut();
        assert!(world
            .query_filtered::<&Node, With<ControlDrawer>>()
            .iter(world)
            .all(|node| node.display == Display::None));
    }

    #[test]
    fn comparison_and_perspective_shortcuts_dispatch_independently_across_input_systems() {
        use crate::campaign_browser::{CampaignBrowserCommand, CampaignBrowserPlugin};
        use crate::observer_io::ObserverSet;

        let atlas = CountyAtlas::parse(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/map/county_atlas.bin"
        )))
        .expect("atlas");
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            InputPlugin,
            CampaignBrowserPlugin,
            crate::navigation::NavigationPlugin,
            crate::test_support::HeadlessVisibilityPlugin,
        ))
        .insert_resource(atlas)
        .init_resource::<SelectedCounty>()
        .init_resource::<ObserverKeyboardClaim>()
        .add_message::<ObserverCommand>()
        // Exercise the actual input systems without launching catalog reads or applying
        // either request. In particular, a second consumer must not hide a collision.
        .configure_sets(Update, ObserverSet::Install.run_if(|| false))
        .configure_sets(Update, ObserverSet::Paint.run_if(|| false))
        .add_systems(Update, keyboard.in_set(ObserverSet::Input));
        app.world_mut().spawn(ObserverCampaignCatalog);

        // Each position, whether K reaches the observer (the settings page and the live world
        // answer it) and whether X reaches the browser (the saved games answer it).
        for (at, perspective, compare) in [
            (
                NavigationSnapshot::title(TitleMenu::SavedGames, Launch::Idle),
                false,
                true,
            ),
            (
                NavigationSnapshot::title(TitleMenu::Settings, Launch::Idle),
                true,
                false,
            ),
            (NavigationSnapshot::in_game(), true, false),
            (NavigationSnapshot::warning(), false, false),
            (
                NavigationSnapshot::title(TitleMenu::Comparison, Launch::Idle),
                false,
                false,
            ),
        ] {
            crate::navigation::support::place_at(&mut app, at);
            for key_code in [KeyCode::KeyK, KeyCode::KeyX] {
                app.world_mut()
                    .resource_mut::<Messages<KeyboardInput>>()
                    .write(KeyboardInput {
                        key_code,
                        logical_key: Key::Unidentified(NativeKey::Unidentified),
                        state: ButtonState::Pressed,
                        text: None,
                        repeat: false,
                        window: Entity::PLACEHOLDER,
                    });
                app.update();
                let observer: Vec<_> = app
                    .world_mut()
                    .resource_mut::<Messages<ObserverCommand>>()
                    .drain()
                    .collect();
                let browser: Vec<_> = app
                    .world_mut()
                    .resource_mut::<Messages<CampaignBrowserCommand>>()
                    .drain()
                    .collect();
                assert_eq!(
                    observer,
                    if perspective && key_code == KeyCode::KeyK {
                        vec![ObserverCommand::Perspective]
                    } else {
                        Vec::new()
                    }
                );
                if compare && key_code == KeyCode::KeyX {
                    assert!(matches!(
                        browser.as_slice(),
                        [CampaignBrowserCommand::Compare]
                    ));
                } else {
                    assert!(
                        browser.is_empty(),
                        "unexpected browser command: {browser:?}"
                    );
                }
                app.world_mut()
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .reset_all();
            }
        }
        let world = app.world_mut();
        let labels: Vec<_> = world
            .query::<&Text>()
            .iter(world)
            .map(|text| &text.0)
            .collect();
        assert!(labels.iter().any(|text| text.as_str() == "Compare  [X]"));
        assert!(!labels.iter().any(|text| text.as_str() == "Compare  [K]"));
    }

    #[test]
    fn quit_shortcut_is_only_available_inside_the_campaign_menu() {
        let atlas = CountyAtlas::parse(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/map/county_atlas.bin"
        )))
        .expect("atlas");
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
        ))
        .insert_resource(atlas)
        .init_resource::<SelectedCounty>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ObserverKeyboardClaim>()
        .add_message::<ObserverCommand>()
        .add_systems(Update, keyboard);
        // The campaigns page is the one menu position where the campaigns column is in scope.
        for menu in [false, true] {
            crate::navigation::support::place_at(
                &mut app,
                if menu {
                    NavigationSnapshot::title(TitleMenu::Campaigns, Launch::Idle)
                } else {
                    NavigationSnapshot::in_game()
                },
            );
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::KeyQ);
            app.update();
            let commands: Vec<_> = app
                .world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .drain()
                .collect();
            assert_eq!(
                commands,
                if menu {
                    vec![ObserverCommand::Quit]
                } else {
                    Vec::new()
                }
            );
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
        }
    }

    fn county_arrow_app() -> (App, usize) {
        let atlas = CountyAtlas::parse(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/map/county_atlas.bin"
        )))
        .expect("atlas");
        let county = (0..atlas.len())
            .find(|index| atlas.county(*index).is_some_and(|row| row.fips == "26099"))
            .expect("Macomb");
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            crate::map::MapPlugin,
        ))
        .insert_resource(atlas)
        .insert_resource(SelectedCounty(Some(county)))
        .init_resource::<ObserverUiState>()
        .init_resource::<ObserverKeyboardClaim>()
        .add_message::<ObserverCommand>()
        .add_systems(Update, keyboard);
        let campaign = babylon_persistence::identity::CampaignId::from_uuid(Uuid::nil());
        let mut session = ObserverSession::new(campaign);
        session.foundation_digest = Some("fixture".into());
        session.ready(0, None);
        app.insert_resource(session).insert_resource(ObserverFrame(
            Some(ObserverEconomySnapshot {
                campaign_id: campaign.as_uuid().to_string(),
                resolve_tick: 0,
                foundation_digest: "fixture".into(),
                tick_content_hash: None,
                nominal_world_hash: None,
                envelope_digest: None,
                visibility: ObserverVisibility::FullObserver,
                production: None,
                counties: ["26099", "26163"]
                    .into_iter()
                    .map(
                        |id| babylon_persistence::observer_reader::ObserverCountyEconomy {
                            county_geoid: id.into(),
                            annual_avg_estabs_count: None,
                            annual_avg_emplvl: None,
                            total_annual_wages: None,
                            annual_avg_wkly_wage: None,
                        },
                    )
                    .collect(),
            }),
            None,
        ));
        crate::navigation::support::place_at(
            &mut app,
            NavigationSnapshot::in_game_at(Place::entering(Workspace::Production)),
        );
        app.update();
        (app, county)
    }

    #[test]
    fn county_arrow_shortcuts_only_change_selection_on_geography() {
        let (mut app, county) = county_arrow_app();
        for view in [Some(Workspace::Production), Some(Workspace::Map)] {
            support::show(
                &mut app,
                Place::entering(view.expect("the case names a workspace")),
            );
            for key in [KeyCode::ArrowLeft, KeyCode::ArrowRight] {
                app.world_mut().resource_mut::<SelectedCounty>().0 = Some(county);
                app.world_mut()
                    .resource_mut::<Messages<KeyboardInput>>()
                    .write(KeyboardInput {
                        key_code: key,
                        logical_key: Key::Unidentified(NativeKey::Unidentified),
                        state: ButtonState::Pressed,
                        text: None,
                        repeat: false,
                        window: Entity::PLACEHOLDER,
                    });
                app.update();
                let after = app.world().resource::<SelectedCounty>().0;
                if view == Some(Workspace::Production) {
                    assert_eq!(after, Some(county));
                } else {
                    assert_ne!(after, Some(county));
                }
                app.world_mut()
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .release(key);
            }
        }
    }
    #[test]
    fn campaign_menu_offers_the_national_observer_and_distinct_maintenance_presets() {
        let mut world = World::new();
        let mut commands = world.commands();
        commands.spawn(Node::default()).with_children(menu_campaign);
        world.flush();
        let texts = world
            .query::<&Text>()
            .iter(&world)
            .map(|text| text.0.clone())
            .collect::<Vec<_>>();
        for label in [
            "Wayne maintenance",
            "Labor shortage",
            "Parts shortage",
            "Statewide Michigan",
            "Regional proofs",
        ] {
            assert!(
                texts.iter().any(|text| text == label),
                "missing {label}: {texts:?}"
            );
        }
        let observer_button = world
            .query::<(&Text, &ChildOf)>()
            .iter(&world)
            .find_map(|(text, parent)| {
                (text.0 == "Observe national economy").then_some(parent.parent())
            })
            .expect("the campaign menu offers the full national observer");
        let choice = world
            .get::<ObserverButton>(observer_button)
            .expect("actionable preset");
        assert!(choice.in_menu);
        assert_eq!(choice.command, ObserverCommand::NewNationalEconomyCampaign);
        let buttons = world
            .query::<&ObserverButton>()
            .iter(&world)
            .filter(|button| format!("{:?}", button.command).contains("NewStatewideMaintenance"))
            .count();
        assert_eq!(buttons, 4);
        for text in texts.iter().filter(|text| text.contains("shortage")) {
            assert!(
                text.chars().count() <= 24,
                "two-column menu titles must fit the 1366 layout: {text}"
            );
        }
    }

    /// One position and what the shell shows there, typed by hand from the old flags: the menu
    /// root, the column that has `Display::Flex`, and the heading.
    struct MenuRow {
        label: &'static str,
        at: NavigationSnapshot,
        root: Visibility,
        column: Option<MenuColumn>,
        caption: &'static str,
    }

    fn menu_row(
        label: &'static str,
        at: NavigationSnapshot,
        root: Visibility,
        column: Option<MenuColumn>,
        caption: &'static str,
    ) -> MenuRow {
        MenuRow {
            label,
            at,
            root,
            column,
            caption,
        }
    }

    /// The eighteen positions in the order of `support::positions`. A title page that is not
    /// the home page shows its column; the comparison keeps the saved games under it, with the
    /// root hidden; the live world and the pause menu show no column.
    fn menu_rows() -> Vec<MenuRow> {
        let mut rows = vec![
            menu_row("warning", NavigationSnapshot::warning(), Hidden, None, ""),
            menu_row("intro", NavigationSnapshot::intro(), Hidden, None, ""),
        ];
        for launch in [Launch::Idle, Launch::Pending] {
            rows.extend([
                menu_row(
                    "title home",
                    NavigationSnapshot::title(TitleMenu::Home, launch),
                    Hidden,
                    None,
                    "",
                ),
                menu_row(
                    "saved games",
                    NavigationSnapshot::title(TitleMenu::SavedGames, launch),
                    Visible,
                    Some(SavedGames),
                    "LOAD GAME",
                ),
                menu_row(
                    "campaigns",
                    NavigationSnapshot::title(TitleMenu::Campaigns, launch),
                    Visible,
                    Some(Campaigns),
                    "OBSERVER CAMPAIGNS",
                ),
                menu_row(
                    "settings",
                    NavigationSnapshot::title(TitleMenu::Settings, launch),
                    Visible,
                    Some(Settings),
                    "SETTINGS",
                ),
                menu_row(
                    "comparison",
                    NavigationSnapshot::title(TitleMenu::Comparison, launch),
                    Hidden,
                    Some(SavedGames),
                    "LOAD GAME",
                ),
            ]);
        }
        rows.extend([
            menu_row("live game", NavigationSnapshot::in_game(), Hidden, None, ""),
            menu_row(
                "time popover",
                NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
                Hidden,
                None,
                "",
            ),
            menu_row(
                "lens popover",
                NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker),
                Hidden,
                None,
                "",
            ),
            menu_row(
                "interface tour",
                NavigationSnapshot::interface_tour(),
                Hidden,
                None,
                "",
            ),
            menu_row(
                "pause menu",
                NavigationSnapshot::pause_menu(),
                Hidden,
                None,
                "",
            ),
            menu_row(
                "game settings",
                NavigationSnapshot::game_settings(),
                Visible,
                Some(Settings),
                "SETTINGS",
            ),
        ]);
        rows
    }

    #[test]
    fn the_menu_shows_its_root_column_and_heading_at_each_position() {
        let rows = menu_rows();
        assert_eq!(
            rows.iter().map(|row| row.at).collect::<Vec<_>>(),
            crate::navigation::support::positions()
        );
        for row in rows {
            assert_eq!(
                menu_presentation(row.at),
                MenuPresentation {
                    root: row.root,
                    column: row.column,
                    caption: row.caption,
                },
                "the pure function at {}",
                row.label
            );
            let mut app = App::new();
            app.add_plugins(MinimalPlugins);
            crate::navigation::support::place_at(&mut app, row.at);
            app.world_mut()
                .run_system_once(|mut commands: Commands| spawn_menu(&mut commands))
                .expect("the menu spawns");
            app.world_mut()
                .run_system_once(paint_menu_pages)
                .expect("the menu paints");
            let world = app.world_mut();
            let root = world
                .query_filtered::<&Visibility, With<ObserverMenu>>()
                .single(world)
                .expect("one menu root");
            assert_eq!(*root, row.root, "the root at {}", row.label);
            let flexing: Vec<_> = world
                .query::<(&MenuSection, &Node)>()
                .iter(world)
                .filter(|(_, node)| node.display == Display::Flex)
                .map(|(section, _)| section.0)
                .collect();
            assert_eq!(
                flexing,
                row.column.into_iter().collect::<Vec<_>>(),
                "the column at {}",
                row.label
            );
            let caption = world
                .query_filtered::<&Text, With<MenuHeading>>()
                .single(world)
                .expect("one heading");
            assert_eq!(caption.0, row.caption, "the heading at {}", row.label);
        }
    }

    #[test]
    fn the_shell_menu_does_not_show_at_the_pause_menu() {
        assert_eq!(
            menu_presentation(NavigationSnapshot::pause_menu()),
            MenuPresentation {
                root: Hidden,
                column: None,
                caption: "",
            }
        );
    }

    /// One position and which buttons the shell lets through there, typed by hand: a settings
    /// button of the menu, the reopen button, a campaigns button, then the world's Step, the
    /// time drawer's play button and the lens drawer's Money button.
    struct ButtonRow {
        label: &'static str,
        at: NavigationSnapshot,
        menu: [bool; 3],
        world: [bool; 3],
    }

    fn button_row(
        label: &'static str,
        at: NavigationSnapshot,
        menu: [bool; 3],
        world: [bool; 3],
    ) -> ButtonRow {
        ButtonRow {
            label,
            at,
            menu,
            world,
        }
    }

    fn button_rows() -> Vec<ButtonRow> {
        const NONE: [bool; 3] = [false; 3];
        let mut rows = vec![
            button_row("warning", NavigationSnapshot::warning(), NONE, NONE),
            button_row("intro", NavigationSnapshot::intro(), NONE, NONE),
        ];
        for launch in [Launch::Idle, Launch::Pending] {
            rows.extend([
                button_row(
                    "title home",
                    NavigationSnapshot::title(TitleMenu::Home, launch),
                    NONE,
                    NONE,
                ),
                button_row(
                    "saved games",
                    NavigationSnapshot::title(TitleMenu::SavedGames, launch),
                    [false, true, false],
                    NONE,
                ),
                button_row(
                    "campaigns",
                    NavigationSnapshot::title(TitleMenu::Campaigns, launch),
                    [false, false, true],
                    NONE,
                ),
                button_row(
                    "settings",
                    NavigationSnapshot::title(TitleMenu::Settings, launch),
                    [true, false, false],
                    NONE,
                ),
                button_row(
                    "comparison",
                    NavigationSnapshot::title(TitleMenu::Comparison, launch),
                    NONE,
                    NONE,
                ),
            ]);
        }
        rows.extend([
            button_row(
                "live game",
                NavigationSnapshot::in_game(),
                NONE,
                [true, false, false],
            ),
            button_row(
                "time popover",
                NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
                NONE,
                [true, true, false],
            ),
            button_row(
                "lens popover",
                NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker),
                NONE,
                [true, false, true],
            ),
            // The tour shows the world's controls; the shell admits none of them while it is up.
            button_row(
                "interface tour",
                NavigationSnapshot::interface_tour(),
                NONE,
                [true, false, false],
            ),
            button_row("pause menu", NavigationSnapshot::pause_menu(), NONE, NONE),
            button_row(
                "game settings",
                NavigationSnapshot::game_settings(),
                [true, false, false],
                NONE,
            ),
        ]);
        rows
    }

    #[test]
    fn each_shell_button_is_let_through_where_the_old_flags_let_it_through() {
        let session = ObserverSession::new(babylon_persistence::identity::CampaignId::from_uuid(
            Uuid::from_u128(1),
        ));
        let ui = ObserverUiState::default();
        let button = |command, in_menu| ObserverButton { command, in_menu };
        let through = |button: ObserverButton, at: NavigationSnapshot| {
            button_visible(
                button,
                at,
                &ui,
                &session,
                Some(Workspace::Map),
                Visibility::Visible,
            ) && menu_scope_visible(button, at)
        };
        let rows = button_rows();
        assert_eq!(
            rows.iter().map(|row| row.at).collect::<Vec<_>>(),
            crate::navigation::support::positions()
        );
        for row in rows {
            let at = row.at;
            for (name, expected, found) in [
                (
                    "settings",
                    row.menu[0],
                    through(button(ObserverCommand::UiScale, true), at),
                ),
                (
                    "reopen",
                    row.menu[1],
                    through(button(ObserverCommand::ReopenCampaign, true), at),
                ),
                (
                    "campaigns",
                    row.menu[2],
                    through(button(ObserverCommand::NewCampaign, true), at),
                ),
                (
                    "step",
                    row.world[0],
                    through(button(ObserverCommand::Step, false), at),
                ),
                (
                    "play",
                    row.world[1],
                    through(button(ObserverCommand::TogglePlay, false), at),
                ),
                (
                    "money",
                    row.world[2],
                    through(button(ObserverCommand::Money, false), at),
                ),
            ] {
                assert_eq!(found, expected, "the {name} button at {}", row.label);
            }
        }
    }

    #[test]
    fn the_inspector_shows_over_the_live_world_alone() {
        for at in crate::navigation::support::positions() {
            let live = [
                NavigationSnapshot::in_game(),
                NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
                NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker),
                NavigationSnapshot::interface_tour(),
            ]
            .contains(&at);
            assert_eq!(
                inspector_visibility(at),
                if live {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                },
                "the inspector at {at:?}"
            );
        }
    }

    #[test]
    fn each_drawer_shows_at_its_own_popover_alone() {
        for at in crate::navigation::support::positions() {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .init_resource::<ObserverUiState>()
                .init_resource::<ObserverFrame>()
                .insert_resource(ObserverSession::new(
                    babylon_persistence::identity::CampaignId::from_uuid(Uuid::from_u128(1)),
                ));
            crate::navigation::support::place_at(&mut app, at);
            app.world_mut()
                .run_system_once(|mut commands: Commands| spawn_drawers(&mut commands))
                .expect("the drawers spawn");
            app.add_systems(Update, paint_view_controls);
            app.update();
            let world = app.world_mut();
            for (drawer, node) in world.query::<(&ControlDrawer, &Node)>().iter(world) {
                let expected = match drawer.0 {
                    PopoverKind::TimeControls => {
                        at == NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls)
                    }
                    PopoverKind::LensPicker => {
                        at == NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker)
                    }
                };
                assert_eq!(
                    node.display == Display::Flex,
                    expected,
                    "the {:?} drawer at {at:?}",
                    drawer.0
                );
            }
        }
    }

    #[test]
    fn escape_sends_what_the_old_keyboard_sent_at_each_position() {
        let atlas = CountyAtlas::parse(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/map/county_atlas.bin"
        )))
        .expect("atlas");
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
        ))
        .insert_resource(atlas)
        .init_resource::<SelectedCounty>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ObserverKeyboardClaim>()
        .add_message::<ObserverCommand>()
        .add_systems(Update, keyboard);
        let michigan = MapLevel::State(UsState::of_county("26163").expect("a state"));
        let in_a_state = NavigationSnapshot::in_game().with_map_level(michigan);
        for at in crate::navigation::support::positions().into_iter().chain([
            in_a_state,
            in_a_state.at(Place::CLASSES),
            NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker)
                .with_map_level(michigan),
        ]) {
            crate::navigation::support::place_at(&mut app, at);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Escape);
            app.update();
            let sent: Vec<_> = app
                .world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .drain()
                .collect();
            // Only the live world answers Escape here: the pause menu is its own handler, and
            // every cover and menu is a position where this keyboard says nothing.
            let expected = if at == in_a_state {
                // On the map the open state closes first.
                vec![ObserverCommand::WholeCountry]
            } else if let Some(kind) = at.popover().and_then(PopoverKind::of) {
                vec![ObserverCommand::Disclosure(kind)]
            } else if at.world_clear() {
                vec![ObserverCommand::Menu]
            } else {
                Vec::new()
            };
            assert_eq!(sent, expected, "Escape at {at:?}");
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
        }
    }

    #[test]
    fn a_move_in_the_tree_repaints_the_drawers_with_no_other_change() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ObserverUiState>()
            .init_resource::<ObserverFrame>()
            .insert_resource(ObserverSession::new(
                babylon_persistence::identity::CampaignId::from_uuid(Uuid::from_u128(1)),
            ));
        crate::navigation::support::place_at(
            &mut app,
            NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
        );
        app.world_mut()
            .run_system_once(|mut commands: Commands| spawn_drawers(&mut commands))
            .expect("the drawers spawn");
        app.add_systems(Update, paint_view_controls);
        let time_drawer = |app: &mut App| {
            let world = app.world_mut();
            world
                .query::<(&ControlDrawer, &Node)>()
                .iter(world)
                .find(|(drawer, _)| drawer.0 == PopoverKind::TimeControls)
                .map(|(_, node)| node.display)
                .expect("the time drawer")
        };
        app.update();
        app.update();
        assert_eq!(time_drawer(&mut app), Display::Flex);
        // Nothing but the position moves: the pause menu leaves the popover.
        crate::navigation::support::put_at(&mut app, NavigationSnapshot::pause_menu());
        app.update();
        assert_eq!(time_drawer(&mut app), Display::None);
        crate::navigation::support::put_at(
            &mut app,
            NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
        );
        app.update();
        assert_eq!(time_drawer(&mut app), Display::Flex);
    }

    #[test]
    fn a_move_in_the_tree_repaints_the_inspector_with_no_other_change() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ObserverUiState>()
            .insert_resource(ObserverSession::new(
                babylon_persistence::identity::CampaignId::from_uuid(Uuid::from_u128(1)),
            ))
            .init_resource::<UiScale>();
        install_world_report_fixture(&mut app, UVec2::new(1366, 768));
        crate::navigation::support::place_at(&mut app, NavigationSnapshot::in_game());
        let inspector = |app: &mut App| {
            let world = app.world_mut();
            *world
                .query_filtered::<&Visibility, With<ObserverInspector>>()
                .single(world)
                .expect("the one inspector")
        };
        app.update();
        app.update();
        assert_eq!(inspector(&mut app), Visibility::Visible);
        crate::navigation::support::put_at(&mut app, NavigationSnapshot::pause_menu());
        app.update();
        assert_eq!(inspector(&mut app), Visibility::Hidden);
        crate::navigation::support::put_at(&mut app, NavigationSnapshot::in_game());
        app.update();
        assert_eq!(inspector(&mut app), Visibility::Visible);
    }
}
