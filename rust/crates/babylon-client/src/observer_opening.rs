//! Presentation-only opening sequence. It cannot advance or admit a campaign.

use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::ecs::system::SystemParam;
use bevy::image::{ImageLoaderSettings, ImageSampler};
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::window::PrimaryWindow;
use std::path::{Path, PathBuf};

use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::navigation::{Navigate, NavigationSet};
use crate::observer::ObserverSession;
use crate::observer_focus::{ObserverFocusSystems, ObserverFocusTarget, ObserverKeyboardActivate};
use crate::observer_io::ObserverSet;
use crate::observer_ui::{ObserverCommand, ObserverFontRole, ObserverUiState};
use crate::ui;
use bevy::picking::pointer::PointerButton;
use bevy::text::LineHeight;

pub(crate) const PRODUCTION_DURATION: f32 = 9.0;
const IMPACT: f32 = 6.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum OpeningStage {
    #[default]
    Warning,
    Production,
    Title,
    Game,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MenuPage {
    #[default]
    Home,
    InGame,
    SavedGames,
    Campaigns,
    Settings,
}

#[derive(Resource, Default)]
pub(crate) struct OpeningPresentation {
    pub stage: OpeningStage,
    pub menu_page: MenuPage,
    pub launch_pending: bool,
    pub elapsed: f32,
}

impl OpeningPresentation {
    pub(crate) fn saved_games_visible(&self) -> bool {
        self.stage == OpeningStage::Title && self.menu_page == MenuPage::SavedGames
    }
}

#[derive(Component)]
pub(crate) struct ProductionRoot;
#[derive(Component)]
struct ProductionSignature;
#[derive(Component)]
struct StaticSignature;
#[derive(Component)]
struct ProductionCaption(bool);
#[derive(Component)]
struct SkipProduction;
#[derive(Message)]
pub(crate) struct ProductionSkip;

#[derive(AsBindGroup, Asset, TypePath, Debug, Clone)]
struct SignatureMaterial {
    #[uniform(0)]
    clock: Vec4,
    #[uniform(1)]
    pen: Vec4,
    #[texture(2)]
    #[sampler(3)]
    ink: Handle<Image>,
}

impl UiMaterial for SignatureMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://opening/production.wesl".into()
    }
}

#[derive(Resource)]
struct SignaturePen(Vec<[f32; 4]>);

impl SignaturePen {
    fn at(&self, seconds: f32) -> Vec4 {
        let next = self.0.partition_point(|point| point[0] <= seconds);
        let first = self.0[next.saturating_sub(1)];
        let last = self.0[next.min(self.0.len() - 1)];
        let amount = ((seconds - first[0]) / (last[0] - first[0]).max(0.001)).clamp(0.0, 1.0);
        Vec4::new(
            first[1] + (last[1] - first[1]) * amount,
            first[2] + (last[2] - first[2]) * amount,
            last[3],
            0.0,
        )
    }
}

fn label(value: &str, size: f32) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(Color::srgb(0.98, 0.88, 0.78)),
        ObserverFontRole::Display,
        TextLayout::justify(Justify::Center),
        DeclaredSurface::new(SurfaceId::TitleLockup),
    )
}

fn spawn_production(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut materials: ResMut<Assets<SignatureMaterial>>,
) {
    let ink = server
        .load_builder()
        .with_settings(|settings: &mut ImageLoaderSettings| {
            settings.is_srgb = false;
            settings.sampler = ImageSampler::nearest();
        })
        .load("embedded://opening/signature-ink.png");
    let material = materials.add(SignatureMaterial {
        clock: Vec4::ZERO,
        pen: Vec4::ZERO,
        ink,
    });
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::srgb(0.015, 0.008, 0.021)),
            ZIndex(110),
            Visibility::Hidden,
            TabGroup::modal(),
            ProductionRoot,
            DeclaredSurface::new(SurfaceId::TitleLockup),
        ))
        .with_children(|screen| {
            screen.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    top: percent(0),
                    ..default()
                },
                label("A", 50.0),
                ProductionCaption(false),
            ));
            screen.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
                MaterialNode(material),
                ProductionSignature,
                Name::new("Persephone Raskova"),
                DeclaredSurface::new(SurfaceId::TitleLockup),
            ));
            screen.spawn((
                Text::new("Persephone\nRaskova"),
                TextFont::from_font_size(300.0),
                TextColor(Color::srgb(0.97, 0.80, 0.91)),
                TextLayout::justify(Justify::Center),
                LineHeight::RelativeToFont(0.9),
                ObserverFontRole::Script,
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    top: percent(4),
                    display: Display::None,
                    ..default()
                },
                StaticSignature,
                DeclaredSurface::new(SurfaceId::TitleLockup),
            ));
            screen.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    bottom: percent(3),
                    ..default()
                },
                label("PRODUCTION", 60.0),
                ProductionCaption(true),
            ));
            screen
                .spawn((
                    ui::pressable(),
                    SkipProduction,
                    Node {
                        position_type: PositionType::Absolute,
                        right: px(28),
                        bottom: px(18),
                        padding: UiRect::axes(px(16), px(9)),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    ObserverFocusTarget::action(None),
                    DeclaredSurface::new(SurfaceId::TitleLockup),
                ))
                .observe(skip_pointer)
                .with_child((
                    Text::new("SKIP  [ENTER]"),
                    TextFont::from_font_size(15.0),
                    TextColor(Color::srgb(0.65, 0.53, 0.62)),
                    ObserverFontRole::Body,
                ));
        });
}

fn skip_pointer(
    event: On<PointerClick>,
    opening: Res<OpeningPresentation>,
    mut skips: MessageWriter<ProductionSkip>,
) {
    if event.button == PointerButton::Primary && opening.stage == OpeningStage::Production {
        skips.write(ProductionSkip);
    }
}

fn skip_focused(
    event: On<ObserverKeyboardActivate>,
    targets: Query<(), With<SkipProduction>>,
    opening: Res<OpeningPresentation>,
    mut skips: MessageWriter<ProductionSkip>,
) {
    if event.context.is_none()
        && targets.contains(event.entity)
        && opening.stage == OpeningStage::Production
    {
        skips.write(ProductionSkip);
    }
}

fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    opening: Res<OpeningPresentation>,
    mut skips: MessageWriter<ProductionSkip>,
    mut commands: MessageWriter<ObserverCommand>,
) {
    if opening.stage != OpeningStage::Production {
        return;
    }
    if keys.just_pressed(KeyCode::KeyQ) {
        commands.write(ObserverCommand::Quit);
    } else if [
        KeyCode::Enter,
        KeyCode::NumpadEnter,
        KeyCode::Escape,
        KeyCode::Space,
    ]
    .iter()
    .any(|key| keys.just_pressed(*key))
    {
        skips.write(ProductionSkip);
    }
}

/// Moves the opening on: the introduction ends on a skip or its timer, and a launch ends when
/// the runtime answers. Each outcome is an intent to the state tree. The reducer applies it
/// at `NavigationSet::AfterInstall`, so this system runs before that point.
pub(crate) fn advance(
    time: Res<Time>,
    mut opening: ResMut<OpeningPresentation>,
    ui: Res<ObserverUiState>,
    mut skips: MessageReader<ProductionSkip>,
    session: Option<Res<ObserverSession>>,
    mut navigate: MessageWriter<Navigate>,
) {
    if let Some(session) = session {
        if opening.launch_pending {
            if (matches!(
                session.phase,
                crate::observer::SessionPhase::Failed | crate::observer::SessionPhase::Closed
            ) && !session.lifecycle_pending())
                || session.runtime_disconnected()
                || session.quit_requested
            {
                navigate.write(Navigate::LaunchFailed);
            } else if !ui.splash_visible && crate::observer_title::can_continue(&session) {
                navigate.write(Navigate::LaunchReady);
            }
        }
    }
    let skipped = skips.read().count() > 0;
    if opening.stage == OpeningStage::Production {
        opening.elapsed += time.delta_secs();
        let duration = if ui.reduced_motion {
            3.0
        } else {
            PRODUCTION_DURATION
        };
        if skipped || opening.elapsed >= duration {
            navigate.write(Navigate::FinishIntro);
        }
    }
}

fn eligibility(
    opening: Res<OpeningPresentation>,
    mut targets: Query<&mut ObserverFocusTarget, With<SkipProduction>>,
) {
    for mut target in &mut targets {
        let visible = opening.stage == OpeningStage::Production;
        if target.available != visible {
            target.available = visible;
        }
    }
}

type AnimatedSignatureFilter = (With<ProductionSignature>, Without<StaticSignature>);
type StaticSignatureFilter = (With<StaticSignature>, Without<ProductionSignature>);

#[derive(SystemParam)]
struct ProductionNodes<'w, 's> {
    roots: Query<'w, 's, &'static mut Visibility, With<ProductionRoot>>,
    signature: Query<
        'w,
        's,
        (&'static mut Node, &'static MaterialNode<SignatureMaterial>),
        AnimatedSignatureFilter,
    >,
    captions: Query<
        'w,
        's,
        (
            &'static ProductionCaption,
            &'static mut TextFont,
            &'static mut TextColor,
        ),
        Without<StaticSignature>,
    >,
    static_names: Query<'w, 's, (&'static mut Node, &'static mut TextFont), StaticSignatureFilter>,
}

fn animate(
    opening: Res<OpeningPresentation>,
    ui: Res<ObserverUiState>,
    pen: Res<SignaturePen>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    mut nodes: ProductionNodes,
    mut materials: ResMut<Assets<SignatureMaterial>>,
) {
    let visible = opening.stage == OpeningStage::Production;
    for mut root in &mut nodes.roots {
        root.set_if_neq(if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
    if !visible {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let width = window.width() / scale.0;
    let height = window.height() / scale.0;
    let size = Vec2::new(width.min(height * 1.78), width.min(height * 1.78) * 0.5);
    let seconds = if ui.reduced_motion {
        8.8
    } else {
        opening.elapsed
    };
    for (mut node, mut font) in &mut nodes.static_names {
        node.display = if ui.reduced_motion {
            Display::Flex
        } else {
            Display::None
        };
        font.font_size = FontSize::Px(size.x * 0.227);
    }
    for (mut node, handle) in &mut nodes.signature {
        node.display = if ui.reduced_motion {
            Display::None
        } else {
            Display::Flex
        };
        node.width = px(size.x);
        node.height = px(size.y);
        node.left = px((width - size.x) * 0.5);
        node.top = px((height - size.y) * 0.12);
        if let Some(mut material) = materials.get_mut(handle) {
            material.clock = Vec4::new(
                seconds,
                if ui.reduced_motion { 1.0 } else { 0.0 },
                size.x,
                size.y,
            );
            material.pen = pen.at(seconds);
        }
    }
    for (caption, mut font, mut color) in &mut nodes.captions {
        let base = height * if caption.0 { 0.073 } else { 0.05 };
        let impact = ((seconds - IMPACT) * 10.0).max(0.0);
        font.font_size = FontSize::Px(
            base * if caption.0 && seconds >= IMPACT && !ui.reduced_motion {
                1.0 + (-impact).exp() * 1.5
            } else {
                1.0
            },
        );
        color.0 = Color::srgba(
            0.98,
            0.88,
            0.78,
            if caption.0 && seconds < IMPACT {
                0.0
            } else {
                1.0
            },
        );
    }
}

pub(crate) struct OpeningPlugin;
impl Plugin for OpeningPlugin {
    fn build(&self, app: &mut App) {
        let registry = app.world().resource::<EmbeddedAssetRegistry>();
        for (name, bytes) in [
            (
                "production.wesl",
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../assets/opening/production.wesl"
                )) as &[u8],
            ),
            (
                "signature-ink.png",
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../assets/opening/signature-ink.png"
                )) as &[u8],
            ),
        ] {
            registry.insert_asset(PathBuf::from(name), &Path::new("opening").join(name), bytes);
        }
        let points: Vec<[f32; 4]> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/opening/signature-pen.json"
        )))
        .expect("authored production pen trajectory must be valid");
        assert!(
            !points.is_empty(),
            "production pen trajectory must not be empty"
        );
        app.init_resource::<OpeningPresentation>()
            .insert_resource(SignaturePen(points))
            .add_plugins(UiMaterialPlugin::<SignatureMaterial>::default())
            .add_message::<ProductionSkip>()
            .add_observer(skip_focused)
            .add_systems(Startup, spawn_production)
            .add_systems(
                PreUpdate,
                eligibility.in_set(ObserverFocusSystems::Eligibility),
            )
            .add_systems(Update, keyboard.in_set(ObserverSet::Input))
            // `advance` sends its intents before the reducer's last point of the frame, and
            // `animate` paints the position that point leaves.
            .add_systems(
                Update,
                (
                    advance
                        .after(ObserverSet::Install)
                        .after(crate::observer_warning::apply_continue)
                        .before(NavigationSet::AfterInstall),
                    animate
                        .after(NavigationSet::AfterInstall)
                        .before(ObserverSet::Paint),
                )
                    .chain(),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observer::ObserverSession;
    use babylon_persistence::identity::CampaignId;
    use uuid::Uuid;

    #[test]
    fn production_shader_resolves_ui_import_through_bevy_shader_cache() {
        use bevy::asset::AssetId;
        use bevy::shader::{Shader, ShaderCache, ShaderCacheSource};

        let ShaderRef::Path(path) = SignatureMaterial::fragment_shader() else {
            panic!("signature material must load its embedded shader");
        };
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../assets")
            .join(path.path());
        let source = std::fs::read_to_string(file).expect("the material's authored shader exists");
        let mut cache = ShaderCache::<String, ()>::new((), |(), source, _| match source {
            ShaderCacheSource::Wgsl(wgsl) => Ok(wgsl),
            ShaderCacheSource::SpirV(_) => panic!("WESL resolution must produce WGSL"),
        });
        let id = |number| AssetId::Uuid {
            uuid: Uuid::from_u128(number),
        };
        cache.set_shader(
            id(1),
            Shader::from_wesl(
                "struct UiVertexOutput { @location(0) uv: vec2<f32>, };",
                "embedded://bevy_ui_render/ui_vertex_output.wesl",
            ),
        );
        let shader = Shader::from_wesl(source, path.to_string());
        if path.path().extension().and_then(|value| value.to_str()) != Some("wesl") {
            assert!(
                shader.imports.is_empty(),
                "the selected loader cannot resolve imports"
            );
        }
        cache.set_shader(id(2), shader);
        let compiled = cache
            .get(0, id(2), &[])
            .expect("Bevy resolves and compiles the authored import and shader body");
        assert!(compiled.contains("fn fragment"));
    }

    /// The app of the opening's routes: the state tree, `advance` where the plugin puts it, and
    /// the resources `advance` reads.
    fn opening_app() -> App {
        use crate::navigation::NavigationSet;

        let mut app = crate::navigation::support::navigation_app();
        app.insert_resource(Time::<()>::default())
            .init_resource::<OpeningPresentation>()
            .init_resource::<ObserverUiState>()
            .add_message::<ProductionSkip>()
            .add_message::<ObserverCommand>()
            .add_systems(
                Update,
                advance
                    .after(ObserverSet::Install)
                    .before(NavigationSet::AfterInstall),
            );
        app
    }

    fn failed_session() -> ObserverSession {
        let mut session = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(1)));
        session.connected_fixture();
        session.fail("Campaign refused".into());
        session
    }

    #[test]
    fn recovery_launch_waits_for_the_new_campaign_after_a_previous_failure() {
        use crate::navigation::{support, NavigationSnapshot};

        let mut session = failed_session();
        session
            .queue_campaign(
                babylon_persistence::runtime_session::RuntimeSessionTarget::Open {
                    campaign_id: Uuid::from_u128(2).to_string(),
                },
            )
            .expect("the fixture call `queue_campaign` succeeds for the authored inputs");
        let mut app = opening_app();
        app.insert_resource(session);
        support::put_at(&mut app, NavigationSnapshot::launching());
        app.update();
        assert_eq!(support::position(&app), NavigationSnapshot::launching());
        assert!(app.world().resource::<OpeningPresentation>().launch_pending);
        assert!(app.world().resource::<ObserverUiState>().menu_open);
        assert_eq!(support::refusals(&app), 0);
    }

    #[test]
    fn production_skip_opens_title_without_emitting_gameplay_commands() {
        use crate::navigation::{support, NavigationSnapshot};

        let mut app = opening_app();
        support::put_at(&mut app, NavigationSnapshot::intro());
        app.world_mut().write_message(ProductionSkip);
        app.update();
        assert_eq!(support::position(&app), NavigationSnapshot::title_home());
        assert_eq!(support::refusals(&app), 0);
        assert_eq!(
            app.world().resource::<OpeningPresentation>().stage,
            OpeningStage::Title
        );
        assert!(!app.world().resource::<ObserverUiState>().splash_visible);
        assert!(app.world().resource::<ObserverUiState>().menu_open);
        assert!(app
            .world()
            .resource::<Messages<ObserverCommand>>()
            .is_empty());
    }

    #[test]
    fn the_production_timer_opens_the_title() {
        use crate::navigation::{support, NavigationSnapshot};

        let mut app = opening_app();
        support::put_at(&mut app, NavigationSnapshot::intro());
        app.update();
        assert_eq!(support::position(&app), NavigationSnapshot::intro());
        app.world_mut()
            .resource_mut::<OpeningPresentation>()
            .elapsed = PRODUCTION_DURATION;
        app.update();
        assert_eq!(support::position(&app), NavigationSnapshot::title_home());
        assert_eq!(support::refusals(&app), 0);
    }

    #[test]
    fn a_finished_launch_enters_the_game() {
        use crate::navigation::{support, NavigationSnapshot};

        let mut app = opening_app();
        app.insert_resource(support::continuable_session());
        support::put_at(&mut app, NavigationSnapshot::launching());
        app.update();
        assert_eq!(support::position(&app), NavigationSnapshot::in_game());
        assert_eq!(support::refusals(&app), 0);
        let opening = app.world().resource::<OpeningPresentation>();
        assert_eq!(opening.stage, OpeningStage::Game);
        assert!(!opening.launch_pending);
        assert!(!app.world().resource::<ObserverUiState>().menu_open);
    }

    #[test]
    fn a_failed_or_closed_or_quit_launch_returns_the_title_to_idle() {
        use crate::navigation::{support, NavigationSnapshot};

        let mut quitting = support::continuable_session();
        quitting.quit_requested = true;
        for session in [failed_session(), quitting] {
            let mut app = opening_app();
            app.insert_resource(session);
            support::put_at(&mut app, NavigationSnapshot::launching());
            app.update();
            assert_eq!(support::position(&app), NavigationSnapshot::title_home());
            assert_eq!(support::refusals(&app), 0);
            assert!(!app.world().resource::<OpeningPresentation>().launch_pending);
        }
    }

    #[test]
    fn a_game_menu_does_not_return_to_the_title_screen() {
        use crate::navigation::{support, Navigate, NavigationSnapshot};

        let mut app = opening_app();
        app.insert_resource(support::continuable_session());
        support::put_at(&mut app, NavigationSnapshot::in_game());
        app.update();
        assert_eq!(
            app.world().resource::<OpeningPresentation>().stage,
            OpeningStage::Game
        );
        support::navigate(&mut app, Navigate::TogglePause);
        let opening = app.world().resource::<OpeningPresentation>();
        assert_eq!(opening.stage, OpeningStage::Game);
        assert_eq!(opening.menu_page, MenuPage::InGame);
        assert_eq!(support::position(&app), NavigationSnapshot::pause_menu());
    }
}
