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
use crate::navigation::{Launch, Navigate, Navigation, NavigationSet, Screen};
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
    position: Navigation,
    mut skips: MessageWriter<ProductionSkip>,
) {
    if event.button == PointerButton::Primary && position.screen() == Screen::Intro {
        skips.write(ProductionSkip);
    }
}

fn skip_focused(
    event: On<ObserverKeyboardActivate>,
    targets: Query<(), With<SkipProduction>>,
    position: Navigation,
    mut skips: MessageWriter<ProductionSkip>,
) {
    if event.context.is_none()
        && targets.contains(event.entity)
        && position.screen() == Screen::Intro
    {
        skips.write(ProductionSkip);
    }
}

fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    mut skips: MessageWriter<ProductionSkip>,
    mut commands: MessageWriter<ObserverCommand>,
) {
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
    position: Navigation,
    mut skips: MessageReader<ProductionSkip>,
    session: Option<Res<ObserverSession>>,
    mut navigate: MessageWriter<Navigate>,
) {
    if let Some(session) = session {
        if position.launch() == Some(Launch::Pending) {
            if (matches!(
                session.phase,
                crate::observer::SessionPhase::Failed | crate::observer::SessionPhase::Closed
            ) && !session.lifecycle_pending())
                || session.runtime_disconnected()
                || session.quit_requested
            {
                navigate.write(Navigate::LaunchFailed);
            } else if crate::observer_title::can_continue(&session) {
                navigate.write(Navigate::LaunchReady);
            }
        }
    }
    let skipped = skips.read().count() > 0;
    if position.screen() == Screen::Intro {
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
    position: Navigation,
    mut targets: Query<&mut ObserverFocusTarget, With<SkipProduction>>,
) {
    for mut target in &mut targets {
        let visible = position.screen() == Screen::Intro;
        if target.available != visible {
            target.available = visible;
        }
    }
}

type AnimatedSignatureFilter = (With<ProductionSignature>, Without<StaticSignature>);
type StaticSignatureFilter = (With<StaticSignature>, Without<ProductionSignature>);

#[derive(SystemParam)]
struct ProductionNodes<'w, 's> {
    position: Navigation<'w>,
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
    let visible = nodes.position.screen() == Screen::Intro;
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
            .add_systems(
                Update,
                keyboard
                    .in_set(ObserverSet::Input)
                    .run_if(in_state(Screen::Intro)),
            )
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
    use bevy::picking::backend::HitData;
    use bevy::picking::pointer::{Location, PointerId};
    use std::time::Duration;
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
        }
    }

    #[test]
    fn a_game_menu_does_not_return_to_the_title_screen() {
        use crate::navigation::{support, Navigate, NavigationSnapshot};

        let mut app = opening_app();
        app.insert_resource(support::continuable_session());
        support::put_at(&mut app, NavigationSnapshot::in_game());
        app.update();
        assert_eq!(support::position(&app), NavigationSnapshot::in_game());
        support::navigate(&mut app, Navigate::TogglePause);
        assert_eq!(support::position(&app), NavigationSnapshot::pause_menu());
    }

    use crate::navigation::{support, NavigationSnapshot as At, PopoverKind};
    use crate::navigation::{Launch, TitleMenu};

    /// One position, and what the opening does there, written by hand: whether the
    /// introduction shows, and whether a launch is under way.
    struct Row {
        label: &'static str,
        at: At,
        intro: bool,
        launching: bool,
    }

    fn row(label: &'static str, at: At, intro: bool, launching: bool) -> Row {
        Row {
            label,
            at,
            intro,
            launching,
        }
    }

    fn rows() -> Vec<Row> {
        vec![
            row("warning", At::warning(), false, false),
            row("intro", At::intro(), true, false),
            row(
                "title home",
                At::title(TitleMenu::Home, Launch::Idle),
                false,
                false,
            ),
            row(
                "title saved games",
                At::title(TitleMenu::SavedGames, Launch::Idle),
                false,
                false,
            ),
            row(
                "title campaigns",
                At::title(TitleMenu::Campaigns, Launch::Idle),
                false,
                false,
            ),
            row(
                "title settings",
                At::title(TitleMenu::Settings, Launch::Idle),
                false,
                false,
            ),
            row(
                "title comparison",
                At::title(TitleMenu::Comparison, Launch::Idle),
                false,
                false,
            ),
            row(
                "launching home",
                At::title(TitleMenu::Home, Launch::Pending),
                false,
                true,
            ),
            row(
                "launching saved games",
                At::title(TitleMenu::SavedGames, Launch::Pending),
                false,
                true,
            ),
            row(
                "launching campaigns",
                At::title(TitleMenu::Campaigns, Launch::Pending),
                false,
                true,
            ),
            row(
                "launching settings",
                At::title(TitleMenu::Settings, Launch::Pending),
                false,
                true,
            ),
            row(
                "launching comparison",
                At::title(TitleMenu::Comparison, Launch::Pending),
                false,
                true,
            ),
            row("live game", At::in_game(), false, false),
            row(
                "time popover",
                At::in_game_with_popover(PopoverKind::TimeControls),
                false,
                false,
            ),
            row(
                "lens popover",
                At::in_game_with_popover(PopoverKind::LensPicker),
                false,
                false,
            ),
            row("pause menu", At::pause_menu(), false, false),
            row("game settings", At::game_settings(), false, false),
        ]
    }

    #[test]
    fn the_hand_written_table_names_every_position_once() {
        let rows = rows();
        let positions = support::positions();
        assert_eq!(rows.len(), positions.len());
        for position in positions {
            assert_eq!(rows.iter().filter(|row| row.at == position).count(), 1);
        }
    }

    #[test]
    fn advance_moves_the_introduction_and_the_launch_and_nothing_else() {
        for row in rows() {
            // A skip and a session that can continue: the intro ends, a launch is ready.
            let mut app = opening_app();
            app.insert_resource(support::continuable_session());
            support::put_at(&mut app, row.at);
            app.world_mut().write_message(ProductionSkip);
            app.update();
            let after = support::position(&app);
            if row.intro {
                assert_eq!(after, At::title_home(), "skip at {}", row.label);
            } else if row.launching {
                assert_eq!(after, At::in_game(), "ready at {}", row.label);
            } else {
                assert_eq!(after, row.at, "no move at {}", row.label);
            }
            assert_eq!(support::refusals(&app), 0, "{}", row.label);

            // A failed session: a launch returns to idle on its page; the rest stays.
            let mut app = opening_app();
            app.insert_resource(failed_session());
            support::put_at(&mut app, row.at);
            app.update();
            let after = support::position(&app);
            if row.launching {
                assert_eq!(
                    after.launch(),
                    Some(Launch::Idle),
                    "failed at {}",
                    row.label
                );
                assert_eq!(after.title_page(), row.at.title_page(), "{}", row.label);
            } else {
                assert_eq!(after, row.at, "no move at {}", row.label);
            }
            assert_eq!(support::refusals(&app), 0, "{}", row.label);
        }
    }

    #[test]
    fn the_timer_counts_only_in_the_introduction() {
        for row in rows() {
            let mut app = opening_app();
            support::put_at(&mut app, row.at);
            app.update();
            let elapsed = app.world().resource::<OpeningPresentation>().elapsed;
            app.world_mut()
                .resource_mut::<OpeningPresentation>()
                .elapsed = PRODUCTION_DURATION;
            app.update();
            let after = support::position(&app);
            if row.intro {
                assert_eq!(after, At::title_home(), "{}", row.label);
            } else {
                assert_eq!(after, row.at, "{}", row.label);
                assert!(elapsed <= f32::EPSILON, "{}", row.label);
            }
        }
    }

    /// An app with the introduction's painting and focus systems, one root and one skip button.
    fn paint_app() -> (App, Entity, Entity) {
        let mut app = support::navigation_app();
        app.init_resource::<OpeningPresentation>()
            .init_resource::<ObserverUiState>()
            .init_resource::<UiScale>()
            .init_resource::<Assets<SignatureMaterial>>()
            .insert_resource(SignaturePen(vec![[0.0; 4]]))
            .add_message::<ProductionSkip>()
            .add_message::<ObserverCommand>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_observer(skip_focused)
            .add_systems(PreUpdate, eligibility)
            .add_systems(
                Update,
                (
                    keyboard
                        .in_set(ObserverSet::Input)
                        .run_if(in_state(Screen::Intro)),
                    animate
                        .after(NavigationSet::AfterInstall)
                        .before(ObserverSet::Paint),
                ),
            );
        let root = app
            .world_mut()
            .spawn((ProductionRoot, Visibility::Hidden))
            .id();
        let skip = app
            .world_mut()
            .spawn((SkipProduction, ObserverFocusTarget::action(None)))
            .observe(skip_pointer)
            .id();
        (app, root, skip)
    }

    fn sent<M: Message>(app: &App) -> usize {
        let messages = app.world().resource::<Messages<M>>();
        messages.get_cursor().read(messages).count()
    }

    #[test]
    fn the_introduction_root_and_skip_show_only_on_the_introduction() {
        for row in rows() {
            let (mut app, root, skip) = paint_app();
            support::place_at(&mut app, row.at);
            app.update();
            let expected = if row.intro {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
            assert_eq!(
                *app.world()
                    .get::<Visibility>(root)
                    .expect("the fixture root"),
                expected,
                "{}",
                row.label
            );
            assert_eq!(
                app.world()
                    .get::<ObserverFocusTarget>(skip)
                    .expect("the fixture skip button")
                    .available,
                row.intro,
                "{}",
                row.label
            );
        }
    }

    #[test]
    fn the_skip_routes_and_the_keys_act_only_in_the_introduction() {
        for row in rows() {
            // The pointer.
            let (mut app, _, skip) = paint_app();
            support::place_at(&mut app, row.at);
            app.world_mut().trigger(PointerClick {
                entity: skip,
                pointer: Pointer::new(
                    PointerId::Mouse,
                    Location {
                        target: bevy::camera::NormalizedRenderTarget::None {
                            width: 0,
                            height: 0,
                        },
                        position: Vec2::ZERO,
                    },
                ),
                button: PointerButton::Primary,
                hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
                duration: Duration::ZERO,
                count: 1,
            });
            assert_eq!(
                sent::<ProductionSkip>(&app),
                usize::from(row.intro),
                "click {}",
                row.label
            );

            // The focus route.
            let (mut app, _, skip) = paint_app();
            support::place_at(&mut app, row.at);
            app.world_mut().trigger(ObserverKeyboardActivate {
                entity: skip,
                context: None,
            });
            assert_eq!(
                sent::<ProductionSkip>(&app),
                usize::from(row.intro),
                "focus {}",
                row.label
            );

            // Q quits and Enter skips.
            let (mut app, _, _) = paint_app();
            support::place_at(&mut app, row.at);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::KeyQ);
            app.update();
            assert_eq!(
                sent::<ObserverCommand>(&app),
                usize::from(row.intro),
                "Q {}",
                row.label
            );
            let (mut app, _, _) = paint_app();
            support::place_at(&mut app, row.at);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Enter);
            app.update();
            assert_eq!(
                sent::<ProductionSkip>(&app),
                usize::from(row.intro),
                "Enter {}",
                row.label
            );
        }
    }
}
