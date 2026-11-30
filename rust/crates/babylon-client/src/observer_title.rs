//! The game's illustrated front door and its real campaign destinations.

use bevy::ecs::system::SystemParam;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::navigation::{Launch, Navigate, Navigation, Overlay, Screen, TitleMenu, TitlePage};
use crate::observer::{ObserverSession, SessionPhase};
use crate::observer_controls;
use crate::observer_controls::ControlAvailability;
use crate::observer_focus::{
    ObserverFocusSystems, ObserverFocusTarget, ObserverKeyboardActivate, ObserverKeyboardClaim,
};
use crate::observer_io::ObserverSet;
use crate::observer_progress::OperationProgress;
use crate::observer_theme as theme;
use crate::observer_ui::{ObserverCommand, ObserverFontRole};
use crate::ui;
use crate::ui::Interaction;
use crate::visual_assets::VisualAssets;
use bevy::picking::pointer::PointerButton;

#[derive(Component)]
pub(crate) struct TitleMenuRoot;
#[derive(Component)]
struct TitleBackdrop;
#[derive(Component)]
struct TitleArt;
#[derive(Component)]
struct TitleHeading;
#[derive(Component)]
struct TitleStatus;
#[derive(Component)]
struct TitleActionCaption;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum TitleAction {
    Continue,
    NewGame,
    MichiganControl,
    LoadGame,
    Campaigns,
    Settings,
    Quit,
    Home,
    Resume,
    GameSettings,
    MainMenu,
    GameQuit,
}

/// Activate the ordinary Continue control from an explicitly enabled harness.
#[derive(Event)]
pub(crate) struct ContinueTitle;

pub(crate) fn continue_requested(_event: On<ContinueTitle>, mut input: TitleInput) {
    input.activate(TitleAction::Continue);
}

fn label(value: &str, size: f32, role: ObserverFontRole) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(theme::PAPER),
        role,
        DeclaredSurface::new(SurfaceId::TitleLockup),
    )
}

fn action_button(parent: &mut ChildSpawnerCommands, action: TitleAction, caption: &str) {
    parent
        .spawn((
            ui::pressable(),
            action,
            Node {
                width: percent(100),
                min_height: px(43),
                padding: UiRect::axes(px(18), px(5)),
                border: UiRect::left(px(3)),
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(Color::NONE),
            BorderColor::all(Color::NONE),
            ObserverFocusTarget::action(None),
            DeclaredSurface::new(SurfaceId::TitleLockup),
        ))
        .observe(pointer_action)
        .with_child((
            label(caption, 25.0, ObserverFontRole::Body),
            TitleActionCaption,
        ));
}

pub(crate) fn spawn_back_button(parent: &mut ChildSpawnerCommands) {
    action_button(parent, TitleAction::Home, "‹  Back");
}

pub(crate) fn spawn_game_menu(parent: &mut ChildSpawnerCommands) {
    for (action, caption) in [
        (TitleAction::Resume, "Resume campaign [Esc]"),
        (TitleAction::GameSettings, "Settings"),
        (TitleAction::MainMenu, "Main menu"),
        (TitleAction::GameQuit, "Quit game"),
    ] {
        action_button(parent, action, caption);
    }
    parent.spawn((label("", 14.0, ObserverFontRole::Body), TitleStatus));
}

fn spawn_title(mut commands: Commands, assets: Res<VisualAssets>) {
    spawn_backdrop(&mut commands, &assets);
    spawn_home(&mut commands);
}

fn spawn_backdrop(commands: &mut Commands, assets: &VisualAssets) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(0),
                bottom: px(0),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(theme::INK),
            Visibility::Hidden,
            ZIndex(15),
            TitleBackdrop,
            DeclaredSurface::new(SurfaceId::TitleLockup),
        ))
        .with_children(|backdrop| {
            backdrop.spawn((
                ImageNode::new(assets.hero_liberty.clone()).with_mode(NodeImageMode::Stretch),
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
                TitleArt,
                Pickable::IGNORE,
                DeclaredSurface::new(SurfaceId::TitleLockup),
            ));
            backdrop.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    right: px(0),
                    top: px(0),
                    bottom: px(0),
                    ..default()
                },
                BackgroundGradient::from(LinearGradient::to_right(vec![
                    ColorStop::new(theme::INK.with_alpha(0.02), percent(0)),
                    ColorStop::new(theme::INK.with_alpha(0.08), percent(30)),
                    ColorStop::new(theme::INK.with_alpha(0.78), percent(57)),
                    ColorStop::new(theme::INK.with_alpha(0.96), percent(100)),
                ])),
                Pickable::IGNORE,
                DeclaredSurface::new(SurfaceId::TitleLockup),
            ));
        });
}

fn spawn_home(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(56),
                right: percent(6),
                top: percent(13),
                bottom: percent(7),
                flex_direction: FlexDirection::Column,
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition::default(),
            Visibility::Hidden,
            ZIndex(20),
            TitleMenuRoot,
            TabGroup::modal(),
            DeclaredSurface::new(SurfaceId::TitleLockup),
        ))
        .with_children(|menu| {
            menu.spawn((
                label("BABYLON", 108.0, ObserverFontRole::Display),
                TitleHeading,
            ));
            menu.spawn((
                label("THE FALL OF AMERICA", 21.0, ObserverFontRole::Body),
                Node {
                    margin: UiRect::top(px(-8)),
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
            menu.spawn((
                Node {
                    width: px(56),
                    height: px(3),
                    margin: UiRect::vertical(px(30)),
                    flex_shrink: 0.0,
                    ..default()
                },
                BackgroundColor(theme::RED),
                DeclaredSurface::new(SurfaceId::TitleLockup),
            ));
            menu.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(5),
                width: percent(100),
                max_width: px(380),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|actions| {
                for (action, caption) in [
                    (TitleAction::Continue, "Continue"),
                    (
                        TitleAction::NewGame,
                        "New Game · Wayne in the national world",
                    ),
                    (TitleAction::MichiganControl, "Michigan · organizer control"),
                    (TitleAction::LoadGame, "Load Game"),
                    (TitleAction::Campaigns, "Observer Campaigns"),
                    (TitleAction::Settings, "Settings"),
                    (TitleAction::Quit, "Quit"),
                ] {
                    action_button(actions, action, caption);
                }
            });
            menu.spawn((
                label("", 14.0, ObserverFontRole::Body),
                TitleStatus,
                Node {
                    margin: UiRect::top(px(24)),
                    max_width: px(420),
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
        });
}

pub(crate) fn can_continue(session: &ObserverSession) -> bool {
    matches!(session.phase, SessionPhase::Ready | SessionPhase::Complete)
        && session.foundation_digest.is_some()
        && !session.lifecycle_pending()
        && !session.advance_pending()
        && !session.organizer_control_pending()
        && !session.quit_requested
}

fn action_enabled(action: TitleAction, position: &Navigation, session: &ObserverSession) -> bool {
    let launching = position.launch() == Some(Launch::Pending);
    if action == TitleAction::Quit {
        return true;
    }
    if session.quit_requested {
        return false;
    }
    match action {
        TitleAction::Continue | TitleAction::Resume => !launching && can_continue(session),
        TitleAction::NewGame | TitleAction::MichiganControl => {
            let command = if action == TitleAction::MichiganControl {
                ObserverCommand::NewOrganizerCampaign
            } else {
                ObserverCommand::NewNationalCampaign
            };
            !launching
                && !session.lifecycle_pending()
                && observer_controls::availability(command, session) == ControlAvailability::Enabled
        }
        _ => true,
    }
}

fn action_visible(action: TitleAction, position: &Navigation) -> bool {
    let page = position.title_page();
    let overlay = position.overlay();
    match action {
        TitleAction::Home => {
            matches!(
                page,
                Some(TitleMenu::SavedGames | TitleMenu::Campaigns | TitleMenu::Settings)
            ) || overlay == Some(Overlay::Settings)
        }
        TitleAction::Resume
        | TitleAction::GameSettings
        | TitleAction::MainMenu
        | TitleAction::GameQuit => overlay == Some(Overlay::PauseMenu),
        _ => page == Some(TitleMenu::Home),
    }
}

#[derive(SystemParam)]
pub(crate) struct TitleInput<'w> {
    position: Navigation<'w>,
    session: Res<'w, ObserverSession>,
    commands: MessageWriter<'w, ObserverCommand>,
    navigate: MessageWriter<'w, Navigate>,
}
impl TitleInput<'_> {
    fn activate(&mut self, action: TitleAction) {
        if !action_visible(action, &self.position)
            || !action_enabled(action, &self.position, &self.session)
        {
            return;
        }
        match action {
            TitleAction::Continue | TitleAction::Resume => {
                self.commands.write(ObserverCommand::Menu);
            }
            TitleAction::NewGame => {
                self.commands.write(ObserverCommand::NewNationalCampaign);
            }
            TitleAction::MichiganControl => {
                self.commands.write(ObserverCommand::NewOrganizerCampaign);
            }
            TitleAction::LoadGame => {
                self.navigate
                    .write(Navigate::OpenTitlePage(TitlePage::SavedGames));
            }
            TitleAction::Campaigns => {
                self.navigate
                    .write(Navigate::OpenTitlePage(TitlePage::Campaigns));
            }
            TitleAction::Settings => {
                self.navigate
                    .write(Navigate::OpenTitlePage(TitlePage::Settings));
            }
            TitleAction::GameSettings => {
                self.navigate.write(Navigate::OpenGameSettings);
            }
            TitleAction::MainMenu => {
                self.navigate.write(Navigate::MainMenu);
            }
            TitleAction::Quit | TitleAction::GameQuit => {
                self.commands.write(ObserverCommand::Quit);
            }
            TitleAction::Home => {
                self.navigate.write(Navigate::Back);
            }
        }
    }
}
fn pointer_action(event: On<PointerClick>, actions: Query<&TitleAction>, mut input: TitleInput) {
    if event.button == PointerButton::Primary {
        if let Ok(action) = actions.get(event.entity) {
            input.activate(*action);
        }
    }
}
fn focused_action(
    event: On<ObserverKeyboardActivate>,
    actions: Query<&TitleAction>,
    mut input: TitleInput,
) {
    if event.context.is_none() {
        if let Ok(action) = actions.get(event.entity) {
            input.activate(*action);
        }
    }
}
fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    claimed: Res<ObserverKeyboardClaim>,
    mut input: TitleInput,
) {
    if input.position.comparing() || input.position.world_live() {
        return;
    }
    let paused = input.position.overlay() == Some(Overlay::PauseMenu);
    if keys.just_pressed(KeyCode::Escape) && !claimed.claimed(KeyCode::Escape) {
        if paused {
            input.activate(TitleAction::Resume);
        } else {
            input.activate(TitleAction::Home);
        }
    }
    let home_keys = match input.position.screen() {
        Screen::Warning | Screen::Intro => true,
        Screen::Title => input.position.title_page() == Some(TitleMenu::Home),
        Screen::InGame => false,
    };
    if home_keys {
        for (key, action) in [
            (KeyCode::KeyC, TitleAction::Continue),
            (KeyCode::KeyN, TitleAction::NewGame),
            (KeyCode::KeyQ, TitleAction::Quit),
        ] {
            if keys.just_pressed(key) && !claimed.claimed(key) {
                input.activate(action);
            }
        }
    } else if paused {
        for (key, action) in [
            (KeyCode::KeyC, TitleAction::Resume),
            (KeyCode::KeyQ, TitleAction::GameQuit),
        ] {
            if keys.just_pressed(key) && !claimed.claimed(key) {
                input.activate(action);
            }
        }
    }
}

fn eligibility(
    position: Navigation,
    session: Res<ObserverSession>,
    mut targets: Query<(&TitleAction, &mut ObserverFocusTarget)>,
) {
    for (action, mut target) in &mut targets {
        let available =
            action_visible(*action, &position) && action_enabled(*action, &position, &session);
        if target.available != available {
            target.available = available;
        }
    }
}

type TitleRootFilter = Or<(With<TitleMenuRoot>, With<TitleBackdrop>)>;

#[derive(SystemParam)]
struct TitlePaint<'w> {
    position: Navigation<'w>,
    progress: Option<Res<'w, OperationProgress>>,
    session: Res<'w, ObserverSession>,
}

fn paint(
    context: TitlePaint,
    mut roots: Query<(&mut Visibility, Has<TitleMenuRoot>), TitleRootFilter>,
    mut actions: Query<(
        &Interaction,
        &TitleAction,
        &mut BackgroundColor,
        &mut BorderColor,
        &Children,
        &mut Node,
    )>,
    mut captions: Query<&mut TextColor, With<TitleActionCaption>>,
    mut status: Query<&mut Text, With<TitleStatus>>,
) {
    let TitlePaint {
        position,
        progress,
        session,
    } = context;
    let on_title = position.screen() == Screen::Title && !position.comparing();
    for (mut visibility, home) in &mut roots {
        visibility.set_if_neq(
            if on_title && (!home || position.title_page() == Some(TitleMenu::Home)) {
                Visibility::Visible
            } else {
                Visibility::Hidden
            },
        );
    }
    for (interaction, action, mut background, mut border, children, mut node) in &mut actions {
        node.display = if action_visible(*action, &position) {
            Display::Flex
        } else {
            Display::None
        };
        let enabled = action_enabled(*action, &position, &session);
        let hovered = enabled && *interaction != Interaction::None;
        background.set_if_neq(BackgroundColor(if hovered {
            theme::PAPER.with_alpha(0.055)
        } else {
            Color::NONE
        }));
        border.set_if_neq(BorderColor::all(if hovered {
            theme::RED
        } else {
            Color::NONE
        }));
        for child in children {
            if let Ok(mut color) = captions.get_mut(*child) {
                color.set_if_neq(TextColor(if !enabled {
                    theme::PAPER.with_alpha(0.35)
                } else if *interaction == Interaction::Pressed {
                    theme::RED
                } else {
                    theme::PAPER
                }));
            }
        }
    }
    let caption = if session.quit_requested {
        "Closing game…"
    } else if position.launch() == Some(Launch::Pending) {
        "Starting your game…"
    } else if matches!(session.phase, SessionPhase::Failed | SessionPhase::Closed) {
        session
            .error
            .as_deref()
            .unwrap_or("Campaign unavailable. Load a saved game or start a new one.")
    } else if session.advance_pending() {
        "Finishing the current period…"
    } else if session.lifecycle_pending()
        || matches!(
            session.phase,
            SessionPhase::Connecting | SessionPhase::Loading
        )
    {
        "Opening campaign…"
    } else {
        ""
    };
    let pending = progress.as_deref().and_then(OperationProgress::caption);
    for mut text in &mut status {
        text.set_if_neq(Text::new(pending.as_deref().unwrap_or(caption)));
    }
}

fn layout(
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    assets: Res<VisualAssets>,
    images: Res<Assets<Image>>,
    mut art: Query<&mut Node, With<TitleArt>>,
    mut headings: Query<&mut TextFont, With<TitleHeading>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let viewport = Vec2::new(window.width(), window.height()) / scale.0;
    if let Some(image) = images.get(&assets.hero_liberty) {
        let source = image.size().as_vec2();
        let cover = (viewport.x / source.x).max(viewport.y / source.y);
        let extent = source * cover;
        for mut node in &mut art {
            node.width = px(extent.x);
            node.height = px(extent.y);
            node.left = px((viewport.x - extent.x) * 0.25);
            node.top = px((viewport.y - extent.y) * 0.5);
        }
    }
    for mut font in &mut headings {
        font.font_size = FontSize::Px((viewport.x * 0.077).clamp(60.0, 126.0));
    }
}

pub(crate) struct ObserverTitlePlugin;
impl Plugin for ObserverTitlePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_title)
            .add_observer(focused_action)
            .add_observer(continue_requested)
            .add_systems(
                PreUpdate,
                eligibility.in_set(ObserverFocusSystems::Eligibility),
            )
            .add_systems(Update, keyboard.in_set(ObserverSet::Input))
            .add_systems(Update, (paint, layout).in_set(ObserverSet::Paint));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::NavigationSet;
    use crate::navigation::{support, Launch, NavigationSnapshot, TitleMenu};
    use babylon_persistence::identity::CampaignId;
    use uuid::Uuid;

    #[test]
    fn native_title_buttons_route_national_new_game_and_explicit_michigan_control() {
        let mut app = App::new();
        let mut session = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(1)));
        session.connected_fixture();
        session.ready(0, None);
        session.foundation_digest = Some("admitted".into());
        assert!(session.installed(&session.context()));
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
            crate::navigation::NavigationPlugin,
        ))
        .insert_resource(session)
        .add_message::<ObserverCommand>()
        .add_observer(focused_action)
        .add_systems(Startup, |mut commands: Commands| spawn_home(&mut commands));
        app.update();
        let mut collected: Vec<ObserverCommand> = Vec::new();
        for (action, position) in [
            (
                TitleAction::LoadGame,
                NavigationSnapshot::title(TitleMenu::SavedGames, Launch::Idle),
            ),
            (
                TitleAction::Settings,
                NavigationSnapshot::title(TitleMenu::Settings, Launch::Idle),
            ),
            (
                TitleAction::Campaigns,
                NavigationSnapshot::title(TitleMenu::Campaigns, Launch::Idle),
            ),
            (TitleAction::NewGame, NavigationSnapshot::title_home()),
            (
                TitleAction::MichiganControl,
                NavigationSnapshot::title_home(),
            ),
        ] {
            support::put_at(&mut app, NavigationSnapshot::title_home());
            app.update();
            // Collect the commands as they are written: how long a message survives depends
            // on the wall clock, so the test must not read it frames later.
            collected.extend(
                app.world_mut()
                    .resource_mut::<Messages<ObserverCommand>>()
                    .drain(),
            );
            let entity = app
                .world_mut()
                .query::<(Entity, &TitleAction)>()
                .iter(app.world())
                .find_map(|(entity, candidate)| (*candidate == action).then_some(entity))
                .expect("the fixture yields the searched value");
            app.world_mut().trigger(ObserverKeyboardActivate {
                entity,
                context: None,
            });
            app.update();
            collected.extend(
                app.world_mut()
                    .resource_mut::<Messages<ObserverCommand>>()
                    .drain(),
            );
            assert_eq!(support::position(&app), position);
            assert_eq!(support::refusals(&app), 0);
        }
        assert_eq!(
            collected,
            [
                ObserverCommand::NewNationalCampaign,
                ObserverCommand::NewOrganizerCampaign
            ]
        );
        assert_eq!(
            support::position(&app),
            NavigationSnapshot::title_home(),
            "only an accepted runtime queue may mark a launch pending"
        );
    }

    fn game_menu_app() -> App {
        menu_app_at(NavigationSnapshot::pause_menu())
    }

    /// The menus' app, placed at `position`, with the title backdrop beside the title root.
    fn menu_app_at(position: NavigationSnapshot) -> App {
        let mut session = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(1)));
        session.connected_fixture();
        session.ready(2, None);
        session.foundation_digest = Some("admitted".into());
        assert!(session.installed(&session.context()));
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
            crate::navigation::NavigationPlugin,
        ))
        .insert_resource(session)
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ObserverKeyboardClaim>()
        .add_message::<ObserverCommand>()
        .add_observer(focused_action)
        .add_systems(Update, keyboard.in_set(ObserverSet::Input))
        .add_systems(
            Update,
            (eligibility, paint)
                .chain()
                .after(NavigationSet::AfterInput),
        )
        .add_systems(Startup, |mut commands: Commands| {
            spawn_home(&mut commands);
            commands.spawn((TitleBackdrop, Visibility::Hidden));
            commands.spawn(Node::default()).with_children(|parent| {
                spawn_game_menu(parent);
                spawn_back_button(parent);
            });
        });
        app.update();
        support::put_at(&mut app, position);
        app.update();
        app
    }

    fn activate(app: &mut App, action: TitleAction) {
        let entity = app
            .world_mut()
            .query::<(Entity, &TitleAction)>()
            .iter(app.world())
            .find_map(|(entity, candidate)| (*candidate == action).then_some(entity))
            .expect("the fixture yields the searched value");
        app.world_mut().trigger(ObserverKeyboardActivate {
            entity,
            context: None,
        });
        // The reducer applies the intent in the next frame.
        app.update();
    }

    #[test]
    fn escape_menu_routes_settings_back_and_resume_without_enabling_title_actions() {
        let mut app = game_menu_app();
        let context = app.world().resource::<ObserverSession>().context();
        for (action, target) in app
            .world_mut()
            .query::<(&TitleAction, &ObserverFocusTarget)>()
            .iter(app.world())
        {
            if matches!(
                action,
                TitleAction::Continue | TitleAction::NewGame | TitleAction::Settings
            ) {
                assert!(
                    !target.available,
                    "hidden title controls must remain unavailable"
                );
            }
        }
        activate(&mut app, TitleAction::Settings);
        assert_eq!(support::position(&app), NavigationSnapshot::pause_menu());
        activate(&mut app, TitleAction::GameSettings);
        assert_eq!(support::position(&app), NavigationSnapshot::game_settings());
        for expected_commands in [vec![], vec![ObserverCommand::Menu]] {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Escape);
            app.update();
            assert_eq!(support::position(&app), NavigationSnapshot::pause_menu());
            assert_eq!(support::refusals(&app), 0);
            let commands: Vec<_> = app
                .world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .drain()
                .collect();
            assert_eq!(commands, expected_commands);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
        }
        assert_eq!(app.world().resource::<ObserverSession>().context(), context);
        assert_eq!(support::position(&app).screen(), Screen::InGame);
    }

    #[test]
    fn back_returns_each_title_page_to_home_and_game_settings_to_the_pause_menu() {
        let mut app = game_menu_app();
        for page in [
            TitleMenu::SavedGames,
            TitleMenu::Campaigns,
            TitleMenu::Settings,
        ] {
            support::put_at(&mut app, NavigationSnapshot::title(page, Launch::Idle));
            app.update();
            activate(&mut app, TitleAction::Home);
            assert_eq!(
                support::position(&app),
                NavigationSnapshot::title_home(),
                "Back from {page:?}"
            );
        }
        support::put_at(&mut app, NavigationSnapshot::game_settings());
        app.update();
        activate(&mut app, TitleAction::Home);
        assert_eq!(support::position(&app), NavigationSnapshot::pause_menu());
        assert_eq!(support::refusals(&app), 0);
    }

    fn failed_game_menu() -> App {
        let mut app = game_menu_app();
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        assert!(session.begin_advance().is_some());
        session.fail("Period acknowledgment was lost. Reopen the campaign.".into());
        app.update();
        app
    }

    #[test]
    fn game_menu_recovery_retains_failure_explanation_while_advance_is_pending() {
        let mut app = failed_game_menu();
        assert!(app.world().resource::<ObserverSession>().advance_pending());
        for text in app
            .world_mut()
            .query_filtered::<&Text, With<TitleStatus>>()
            .iter(app.world())
        {
            assert_eq!(
                text.0,
                "Period acknowledgment was lost. Reopen the campaign."
            );
        }
    }

    #[test]
    fn game_menu_recovery_can_reach_existing_load_and_reopen() {
        let mut app = failed_game_menu();
        let context = app.world().resource::<ObserverSession>().context();
        activate(&mut app, TitleAction::Resume);
        assert!(app
            .world()
            .resource::<Messages<ObserverCommand>>()
            .is_empty());
        let main_menu = app
            .world_mut()
            .query::<(&Text, &ChildOf)>()
            .iter(app.world())
            .find_map(|(text, parent)| (text.0 == "Main menu").then_some(parent.parent()))
            .expect("a failed campaign needs an explicit path to the existing recovery menu");
        assert!(
            app.world()
                .get::<ObserverFocusTarget>(main_menu)
                .expect("the fixture world holds the addressed component")
                .available
        );
        app.world_mut().trigger(ObserverKeyboardActivate {
            entity: main_menu,
            context: None,
        });
        app.update();
        assert_eq!(support::position(&app), NavigationSnapshot::title_home());
        assert_eq!(support::refusals(&app), 0);
        activate(&mut app, TitleAction::LoadGame);
        assert_eq!(
            support::position(&app),
            NavigationSnapshot::title(TitleMenu::SavedGames, Launch::Idle)
        );
        assert_eq!(
            observer_controls::availability(
                ObserverCommand::ReopenCampaign,
                app.world().resource::<ObserverSession>()
            ),
            ControlAvailability::Enabled
        );
        assert!(app
            .world()
            .resource::<Messages<ObserverCommand>>()
            .is_empty());
        assert_eq!(app.world().resource::<ObserverSession>().context(), context);
        assert!(app.world().resource::<ObserverSession>().advance_pending());
    }

    #[test]
    fn continue_requires_an_admitted_observation_and_no_pending_authority() {
        let mut session = ObserverSession::new(CampaignId::from_uuid(Uuid::new_v4()));
        assert!(!can_continue(&session));
        session.ready(0, None);
        assert!(session.installed(&session.context()));
        assert!(
            !can_continue(&session),
            "a phase alone does not establish an admitted foundation"
        );
        session.foundation_digest = Some("admitted".into());
        assert!(can_continue(&session));
        session.set_organizer_control_pending(true);
        assert!(!can_continue(&session));
        session.set_organizer_control_pending(false);
        session.quit_requested = true;
        assert!(!can_continue(&session));
    }

    use NavigationSnapshot as At;

    /// A part of the title that shows at a position.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Shows {
        Root,
        Backdrop,
        HomeButtons,
        GameButtons,
        Back,
    }

    /// A group of action buttons, with the part of the title whose visibility they follow.
    type ActionGroup<'a> = (&'a str, &'a [TitleAction], Shows);

    /// One position and what the title does there, written by hand. `keys` is what the keys
    /// C, N and Q send there, in that order; `escape` is the position Escape leaves and what
    /// it sends.
    struct Row {
        label: &'static str,
        at: At,
        shows: Vec<Shows>,
        keys: [Vec<ObserverCommand>; 3],
        escape: (At, Vec<ObserverCommand>),
    }

    fn row(label: &'static str, at: At) -> Row {
        Row {
            label,
            at,
            shows: vec![],
            keys: [vec![], vec![], vec![]],
            escape: (at, vec![]),
        }
    }

    /// A title page: the backdrop shows; the back button shows off the home page.
    fn page(label: &'static str, page: TitleMenu, launch: Launch) -> Row {
        let at = At::title(page, launch);
        let mut row = row(label, at);
        if page != TitleMenu::Comparison {
            row.shows.push(Shows::Backdrop);
        }
        match page {
            TitleMenu::Home => {
                row.shows.extend([Shows::Root, Shows::HomeButtons]);
                row.keys = [
                    if launch == Launch::Idle {
                        vec![ObserverCommand::Menu]
                    } else {
                        vec![]
                    },
                    if launch == Launch::Idle {
                        vec![ObserverCommand::NewNationalCampaign]
                    } else {
                        vec![]
                    },
                    vec![ObserverCommand::Quit],
                ];
            }
            TitleMenu::SavedGames | TitleMenu::Campaigns | TitleMenu::Settings => {
                row.shows.push(Shows::Back);
                row.escape = (At::title(TitleMenu::Home, launch), vec![]);
            }
            TitleMenu::Comparison => {}
        }
        row
    }

    fn rows() -> Vec<Row> {
        let mut pause = row("pause menu", At::pause_menu());
        pause.shows.push(Shows::GameButtons);
        pause.keys = [
            vec![ObserverCommand::Menu],
            vec![],
            vec![ObserverCommand::Quit],
        ];
        pause.escape = (At::pause_menu(), vec![ObserverCommand::Menu]);
        let mut settings = row("game settings", At::game_settings());
        settings.shows.push(Shows::Back);
        settings.escape = (At::pause_menu(), vec![]);
        vec![
            row("warning", At::warning()),
            row("intro", At::intro()),
            page("title home", TitleMenu::Home, Launch::Idle),
            page("title saved games", TitleMenu::SavedGames, Launch::Idle),
            page("title campaigns", TitleMenu::Campaigns, Launch::Idle),
            page("title settings", TitleMenu::Settings, Launch::Idle),
            page("title comparison", TitleMenu::Comparison, Launch::Idle),
            page("launching home", TitleMenu::Home, Launch::Pending),
            page(
                "launching saved games",
                TitleMenu::SavedGames,
                Launch::Pending,
            ),
            page("launching campaigns", TitleMenu::Campaigns, Launch::Pending),
            page("launching settings", TitleMenu::Settings, Launch::Pending),
            page(
                "launching comparison",
                TitleMenu::Comparison,
                Launch::Pending,
            ),
            row("live game", At::in_game()),
            row(
                "time popover",
                At::in_game_with_popover(crate::navigation::PopoverKind::TimeControls),
            ),
            row(
                "lens popover",
                At::in_game_with_popover(crate::navigation::PopoverKind::LensPicker),
            ),
            pause,
            settings,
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

    fn visibility_of<C: Component>(app: &mut App) -> Vec<Visibility> {
        let world = app.world_mut();
        world
            .query_filtered::<&Visibility, With<C>>()
            .iter(world)
            .copied()
            .collect()
    }

    fn shown(on: bool) -> Visibility {
        if on {
            Visibility::Visible
        } else {
            Visibility::Hidden
        }
    }

    #[test]
    fn the_title_roots_and_buttons_show_only_where_the_table_says() {
        let groups: [ActionGroup; 3] = [
            (
                "home buttons",
                &[
                    TitleAction::Continue,
                    TitleAction::NewGame,
                    TitleAction::MichiganControl,
                    TitleAction::LoadGame,
                    TitleAction::Campaigns,
                    TitleAction::Settings,
                    TitleAction::Quit,
                ],
                Shows::HomeButtons,
            ),
            (
                "game buttons",
                &[
                    TitleAction::Resume,
                    TitleAction::GameSettings,
                    TitleAction::MainMenu,
                    TitleAction::GameQuit,
                ],
                Shows::GameButtons,
            ),
            ("back button", &[TitleAction::Home], Shows::Back),
        ];
        for row in rows() {
            let mut app = menu_app_at(row.at);
            assert_eq!(
                visibility_of::<TitleMenuRoot>(&mut app),
                vec![shown(row.shows.contains(&Shows::Root))],
                "root at {}",
                row.label
            );
            assert_eq!(
                visibility_of::<TitleBackdrop>(&mut app),
                vec![shown(row.shows.contains(&Shows::Backdrop))],
                "backdrop at {}",
                row.label
            );
            for (name, actions, expected) in groups {
                for action in actions {
                    let world = app.world_mut();
                    let (display, target) = world
                        .query::<(&Node, &TitleAction, &ObserverFocusTarget)>()
                        .iter(world)
                        .find_map(|(node, candidate, target)| {
                            (candidate == action).then_some((node.display, target.available))
                        })
                        .expect("the fixture spawns the action");
                    let wants = row.shows.contains(&expected);
                    assert_eq!(display == Display::Flex, wants, "{name} at {}", row.label);
                    assert_eq!(
                        target,
                        wants && action_enabled_fixture(*action, &row),
                        "{name} focus at {}",
                        row.label
                    );
                }
            }
        }
    }

    /// Whether the fixture's session lets `action` run at `row`: a launch under way disables
    /// the actions that start one.
    fn action_enabled_fixture(action: TitleAction, row: &Row) -> bool {
        let launching = row.at.launch() == Some(Launch::Pending);
        !(launching
            && matches!(
                action,
                TitleAction::Continue | TitleAction::NewGame | TitleAction::MichiganControl
            ))
    }

    fn sent_commands(app: &mut App) -> Vec<ObserverCommand> {
        let sent = app
            .world_mut()
            .resource_mut::<Messages<ObserverCommand>>()
            .drain()
            .collect();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        sent
    }

    #[test]
    fn the_keys_act_only_where_the_table_says() {
        for row in rows() {
            for (index, key) in [KeyCode::KeyC, KeyCode::KeyN, KeyCode::KeyQ]
                .into_iter()
                .enumerate()
            {
                let mut app = menu_app_at(row.at);
                sent_commands(&mut app);
                app.world_mut()
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .press(key);
                app.update();
                assert_eq!(
                    sent_commands(&mut app),
                    row.keys[index],
                    "{key:?} at {}",
                    row.label
                );
                assert_eq!(support::position(&app), row.at, "{key:?} at {}", row.label);
            }
            let mut app = menu_app_at(row.at);
            sent_commands(&mut app);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Escape);
            app.update();
            assert_eq!(
                sent_commands(&mut app),
                row.escape.1,
                "Escape at {}",
                row.label
            );
            assert_eq!(
                support::position(&app),
                row.escape.0,
                "Escape at {}",
                row.label
            );
            assert_eq!(support::refusals(&app), 0, "{}", row.label);
        }
    }
}
