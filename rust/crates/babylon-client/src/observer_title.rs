//! The game's illustrated front door and its real campaign destinations.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::navigation::{Launch, Navigate, Navigation, Overlay, Screen, TitleMenu, TitlePage};
use crate::observer::{FirstLaunch, ObserverSession, SessionPhase};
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
use babylon_interface::kit::{MenuRow, RowUnavailable};
use babylon_persistence::runtime_session::RuntimeSessionErrorCode;
use bevy::picking::pointer::PointerButton;
use bevy::ui_widgets::Activate;
use std::path::Path;
use std::process::{Child, Command, Stdio};

/// The root of the title's home page column, which `title_home` spawns.
#[derive(Component)]
pub(crate) struct TitleMenuRoot;
#[derive(Component)]
struct TitleBackdrop;
#[derive(Component)]
struct TitleArt;
#[derive(Component)]
struct TitleActionCaption;

/// What a title control does. A row of the home page, a row of the pause dialog and the back button
/// each carry one; [`TitleInput::activate`] carries it out.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TitleAction {
    /// Continue the loaded campaign.
    Continue,
    /// Start the national campaign.
    NewGame,
    /// Start the organizer campaign in Michigan.
    MichiganControl,
    /// Open the small test economy as its own process.
    SmallWorld,
    /// Open the saved games.
    LoadGame,
    /// Open the observer campaigns.
    Campaigns,
    /// Open the settings.
    Settings,
    /// Quit the game.
    Quit,
    /// Go back one step.
    Home,
    /// Resume the paused campaign.
    Resume,
    /// Open the in-game settings.
    GameSettings,
    /// Leave the pause menu for the title's home page.
    MainMenu,
    /// Quit from the pause menu.
    GameQuit,
}

/// Activate the ordinary Continue control from an explicitly enabled harness.
#[derive(Event)]
pub(crate) struct ContinueTitle;

/// Start the small test economy as its own process: it has no campaign, pipe or database.
#[derive(Event, Clone, Copy, Debug)]
pub(crate) struct OpenSmallWorld;

/// The small world's process while it runs, and why one could not start.
#[derive(Resource, Default)]
pub(crate) struct SmallWorldProcess {
    child: Option<Child>,
    failure: Option<String>,
}

/// The client's own executable with `--small-world` and no standard streams.
pub(crate) fn small_world_command(exe: &Path) -> Command {
    let mut command = Command::new(exe);
    command
        .arg("--small-world")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn open_small_world(_event: On<OpenSmallWorld>, mut process: ResMut<SmallWorldProcess>) {
    if process
        .child
        .as_mut()
        .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    {
        return;
    }
    match std::env::current_exe().and_then(|exe| small_world_command(&exe).spawn()) {
        Ok(child) => {
            process.child = Some(child);
            process.failure = None;
        }
        Err(error) => {
            process.child = None;
            process.failure = Some(format!("The test economy could not start: {error}"));
        }
    }
}

fn reap_small_world(mut process: ResMut<SmallWorldProcess>) {
    let Some(child) = process.child.as_mut() else {
        return;
    };
    match child.try_wait() {
        Ok(None) => {}
        Ok(Some(_)) => process.child = None,
        Err(error) => {
            process.child = None;
            process.failure = Some(format!("The test economy could not start: {error}"));
        }
    }
}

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

fn spawn_title(mut commands: Commands, assets: Res<VisualAssets>) {
    spawn_backdrop(&mut commands, &assets);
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

/// Whether the session can carry on into the game: an admitted, ready campaign with no pending
/// authority and no quit under way. Continue and Resume both need it.
pub(crate) fn can_continue(session: &ObserverSession) -> bool {
    matches!(session.phase, SessionPhase::Ready | SessionPhase::Complete)
        && session.foundation_digest.is_some()
        && !session.lifecycle_pending()
        && !session.advance_pending()
        && !session.organizer_control_pending()
        && !session.quit_requested
}

/// Whether `action` can run now: Quit and Quit game always (a kit list needs one row it can
/// select while a quit is under way); every other action not while a quit is requested;
/// Continue and Resume only when the session can continue and no launch is pending, and Continue
/// not for the placeholder that a first launch opens; the two
/// new-campaign actions only when no launch or lifecycle is pending and the command is enabled.
pub(crate) fn action_enabled(
    action: TitleAction,
    position: &Navigation,
    session: &ObserverSession,
) -> bool {
    let launching = position.launch() == Some(Launch::Pending);
    if matches!(action, TitleAction::Quit | TitleAction::GameQuit) {
        return true;
    }
    if session.quit_requested {
        return false;
    }
    match action {
        TitleAction::Continue => !launching && can_continue(session) && !session.is_placeholder(),
        TitleAction::Resume => !launching && can_continue(session),
        TitleAction::NewGame | TitleAction::MichiganControl => {
            let command = if action == TitleAction::MichiganControl {
                ObserverCommand::NewOrganizerCampaign
            } else {
                ObserverCommand::NewNationalCampaign
            };
            !launching
                && !session.lifecycle_pending()
                && observer_controls::campaign_availability(command, session)
                    == ControlAvailability::Enabled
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
pub(crate) struct TitleInput<'w, 's> {
    position: Navigation<'w>,
    session: Res<'w, ObserverSession>,
    commands: MessageWriter<'w, ObserverCommand>,
    navigate: MessageWriter<'w, Navigate>,
    world: Commands<'w, 's>,
}
impl TitleInput<'_, '_> {
    /// Carry out `action` when the position shows it and the session allows it; else do nothing.
    pub(crate) fn activate(&mut self, action: TitleAction) {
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
            TitleAction::SmallWorld => self.world.trigger(OpenSmallWorld),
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
/// The reason a row gives when the status sentence is empty.
const NOT_AVAILABLE: &str = "Not available now";
/// Why Continue is closed before the player's first game.
const NO_SAVED_GAME: &str = "You have no saved game yet";

/// Why Continue is closed after a launch that found no saved game of this version.
fn no_saved_game(launch: &FirstLaunch) -> String {
    launch.earlier_version.as_ref().map_or_else(
        || NO_SAVED_GAME.to_owned(),
        |version| format!("Your saved game is from version {version} and only opens in it"),
    )
}

/// What decides whether a row can run: the position, the session and the running operation.
#[derive(SystemParam)]
pub(crate) struct Standing<'w> {
    position: Navigation<'w>,
    session: Res<'w, ObserverSession>,
    progress: Option<Res<'w, OperationProgress>>,
    small_world: Option<Res<'w, SmallWorldProcess>>,
}

impl Standing<'_> {
    /// The sentence a page shows for the state of the game.
    pub(crate) fn sentence(&self) -> String {
        status_sentence(&self.position, &self.session, self.progress.as_deref())
    }

    /// The home page's status line: the status sentence, or why the small world could not start
    /// when that sentence is empty and the title shows its home page. A row's reason never
    /// takes the second.
    pub(crate) fn status_line(&self) -> String {
        let sentence = self.sentence();
        if !sentence.is_empty() || self.position.title_page() != Some(TitleMenu::Home) {
            return sentence;
        }
        self.small_world
            .as_deref()
            .and_then(|process| process.failure.as_deref())
            .unwrap_or_default()
            .to_owned()
    }

    /// The number the open game's dice are rolled from, once it is known.
    pub(crate) fn dice(&self) -> Option<i64> {
        self.session.seed
    }

    /// Why `action` cannot run now, or `None` when it can: `sentence`, the status sentence of
    /// this frame, when it has words, else a plain refusal.
    pub(crate) fn refusal(&self, action: TitleAction, sentence: &str) -> Option<String> {
        if action_enabled(action, &self.position, &self.session) {
            return None;
        }
        Some(if sentence.is_empty() {
            match self.session.first_launch() {
                Some(launch) if action == TitleAction::Continue => no_saved_game(launch),
                _ => NOT_AVAILABLE.to_owned(),
            }
        } else {
            sentence.to_owned()
        })
    }
}

/// What the title says of a saved game that this build cannot read. It has one line to say it in: the
/// keys stand right under it.
const SAVE_NOT_OPENED: &str = "This save won't open. It may be from an older version.";

/// The sentence under the title's controls: why the game is waiting, or nothing.
///
/// The home page and the pause dialog show it under their lists. A caption from the running
/// operation wins over the session's own state.
pub(crate) fn status_sentence(
    position: &Navigation,
    session: &ObserverSession,
    progress: Option<&OperationProgress>,
) -> String {
    let caption = if session.quit_requested {
        "Closing game…"
    } else if position.launch() == Some(Launch::Pending) {
        "Starting your game…"
    } else if matches!(session.phase, SessionPhase::Failed | SessionPhase::Closed) {
        match session.error.as_deref() {
            Some(error) if error == RuntimeSessionErrorCode::StorageRefused.to_string() => {
                SAVE_NOT_OPENED
            }
            Some(error) => error,
            None => "Campaign unavailable. Load a saved game or start a new one.",
        }
    } else if session.advance_pending() {
        "Finishing the current period…"
    } else if session.lifecycle_pending()
        || matches!(
            session.phase,
            SessionPhase::Connecting | SessionPhase::Loading
        )
    {
        "Opening your game…"
    } else {
        ""
    };
    progress
        .and_then(OperationProgress::caption)
        .unwrap_or_else(|| caption.to_owned())
}

/// Carries out the action of the kit row an `Activate` reached.
fn row_activated(
    activate: On<Activate>,
    rows: Query<&TitleAction, With<MenuRow>>,
    mut input: TitleInput,
) {
    if let Ok(action) = rows.get(activate.entity) {
        input.activate(*action);
    }
}

/// Keeps each kit row's `RowUnavailable` in step with whether its action can run.
fn follow_availability(
    mut commands: Commands,
    standing: Standing,
    rows: Query<(Entity, &TitleAction, Option<&RowUnavailable>), With<MenuRow>>,
) {
    let sentence = standing.sentence();
    for (row, action, current) in &rows {
        let wanted = standing.refusal(*action, &sentence).map(RowUnavailable);
        if current == wanted.as_ref() {
            continue;
        }
        match wanted {
            Some(reason) => commands.entity(row).insert(reason),
            None => commands.entity(row).remove::<RowUnavailable>(),
        };
    }
}

/// Installs what the kit pages of the title and the pause menu share: the observer that carries
/// out a row's action and the upkeep of the rows' availability.
pub(crate) struct TitleControlsPlugin;

impl TitleControlsPlugin {
    /// Installs the plugin once, however many pages ask for it.
    pub(crate) fn ensure(app: &mut App) {
        if !app.is_plugin_added::<Self>() {
            app.add_plugins(Self);
        }
    }
}

impl Plugin for TitleControlsPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(row_activated)
            .add_systems(Update, follow_availability.in_set(ObserverSet::Paint));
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
/// Carries out the title's keys: Escape, and C, N and Q where each acts.
pub(crate) fn keyboard(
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

#[derive(SystemParam)]
struct TitlePaint<'w> {
    position: Navigation<'w>,
    session: Res<'w, ObserverSession>,
}

fn paint(
    context: TitlePaint,
    mut backdrops: Query<&mut Visibility, With<TitleBackdrop>>,
    mut actions: Query<(
        &Interaction,
        &TitleAction,
        &mut BackgroundColor,
        &mut BorderColor,
        &Children,
        &mut Node,
    )>,
    mut captions: Query<&mut TextColor, With<TitleActionCaption>>,
) {
    let TitlePaint { position, session } = context;
    let on_title = position.screen() == Screen::Title && !position.comparing();
    for mut visibility in &mut backdrops {
        visibility.set_if_neq(if on_title {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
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
}

fn layout(
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    assets: Res<VisualAssets>,
    images: Res<Assets<Image>>,
    mut art: Query<&mut Node, With<TitleArt>>,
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
}

pub(crate) struct ObserverTitlePlugin;
impl Plugin for ObserverTitlePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SmallWorldProcess>()
            .add_systems(Startup, spawn_title)
            .add_observer(focused_action)
            .add_observer(open_small_world)
            .add_observer(continue_requested)
            .add_systems(
                PreUpdate,
                eligibility.in_set(ObserverFocusSystems::Eligibility),
            )
            .add_systems(
                Update,
                (keyboard, reap_small_world).in_set(ObserverSet::Input),
            )
            .add_systems(Update, (paint, layout).in_set(ObserverSet::Paint));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::NavigationSet;
    use crate::navigation::{support, Launch, NavigationSnapshot, TitleMenu};
    use babylon_persistence::identity::CampaignId;
    use bevy::ecs::system::RunSystemOnce as _;
    use uuid::Uuid;

    fn game_menu_app() -> App {
        menu_app_at(NavigationSnapshot::pause_menu())
    }

    /// Opens of the small world, counted by the test's observer.
    #[derive(Resource, Default)]
    struct SmallWorldOpened(u32);

    #[test]
    fn a_closed_continue_says_which_version_holds_the_players_game() {
        assert_eq!(
            super::no_saved_game(&FirstLaunch::default()),
            "You have no saved game yet"
        );
        let earlier = FirstLaunch {
            earlier_version: Some("0.5.0".into()),
        };
        assert_eq!(
            super::no_saved_game(&earlier),
            "Your saved game is from version 0.5.0 and only opens in it"
        );
    }

    #[test]
    fn the_small_world_action_opens_it_once_and_sends_no_command() {
        let mut app = menu_app_at(NavigationSnapshot::title_home());
        app.init_resource::<SmallWorldOpened>().add_observer(
            |_event: On<OpenSmallWorld>, mut opened: ResMut<SmallWorldOpened>| {
                opened.0 += 1;
            },
        );
        send(&mut app, TitleAction::SmallWorld);
        assert_eq!(app.world().resource::<SmallWorldOpened>().0, 1);
        assert!(app
            .world()
            .resource::<Messages<ObserverCommand>>()
            .is_empty());
        assert_eq!(support::position(&app), NavigationSnapshot::title_home());
    }

    #[test]
    fn the_small_world_action_belongs_to_the_home_page_alone() {
        let mut app = game_menu_app();
        app.init_resource::<SmallWorldOpened>().add_observer(
            |_event: On<OpenSmallWorld>, mut opened: ResMut<SmallWorldOpened>| {
                opened.0 += 1;
            },
        );
        send(&mut app, TitleAction::SmallWorld);
        assert_eq!(app.world().resource::<SmallWorldOpened>().0, 0);
    }

    #[test]
    fn a_failed_small_world_start_is_said_on_the_home_page_alone() {
        let failure = "The test economy could not start: no such file";
        let sentence = |app: &mut App| {
            app.world_mut()
                .run_system_once(|standing: Standing| standing.status_line())
                .expect("the sentence is read")
        };
        let mut home = menu_app_at(NavigationSnapshot::title_home());
        assert_eq!(sentence(&mut home), "");
        home.insert_resource(SmallWorldProcess {
            child: None,
            failure: Some(failure.to_owned()),
        });
        assert_eq!(sentence(&mut home), failure);
        let mut paused = game_menu_app();
        paused.insert_resource(SmallWorldProcess {
            child: None,
            failure: Some(failure.to_owned()),
        });
        assert_eq!(sentence(&mut paused), "");
    }

    #[test]
    fn a_failed_small_world_start_is_no_rows_reason() {
        let failure = "The test economy could not start: no such file";
        let mut app = menu_app_at(NavigationSnapshot::title_home());
        app.world_mut()
            .resource_mut::<ObserverSession>()
            .foundation_digest = None;
        app.insert_resource(SmallWorldProcess {
            child: None,
            failure: Some(failure.to_owned()),
        });
        let (reason, line) = app
            .world_mut()
            .run_system_once(|standing: Standing| {
                (
                    standing.refusal(TitleAction::Continue, &standing.sentence()),
                    standing.status_line(),
                )
            })
            .expect("the sentences are read");
        assert_eq!(reason.as_deref(), Some(NOT_AVAILABLE));
        assert_eq!(line, failure);
    }

    #[test]
    fn the_small_world_starts_as_its_own_process() {
        let command = small_world_command(Path::new("/x/b"));
        assert_eq!(command.get_program(), "/x/b");
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, ["--small-world"]);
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
            commands.spawn((TitleBackdrop, Visibility::Hidden));
            commands.spawn(Node::default()).with_children(|parent| {
                spawn_back_button(parent);
            });
        });
        app.update();
        support::put_at(&mut app, position);
        app.update();
        app
    }

    /// Carry out `action` as a key or a row would, then run the frame that applies its intent.
    fn send(app: &mut App, action: TitleAction) {
        app.world_mut()
            .run_system_once(move |mut input: TitleInput| input.activate(action))
            .expect("the activation runs");
        app.update();
    }

    #[test]
    fn escape_menu_routes_settings_back_and_resume_without_enabling_title_actions() {
        let mut app = game_menu_app();
        let context = app.world().resource::<ObserverSession>().context();
        // The home page's actions do nothing under the pause menu.
        send(&mut app, TitleAction::Settings);
        assert_eq!(support::position(&app), NavigationSnapshot::pause_menu());
        send(&mut app, TitleAction::GameSettings);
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
            send(&mut app, TitleAction::Home);
            assert_eq!(
                support::position(&app),
                NavigationSnapshot::title_home(),
                "Back from {page:?}"
            );
        }
        support::put_at(&mut app, NavigationSnapshot::game_settings());
        app.update();
        send(&mut app, TitleAction::Home);
        assert_eq!(support::position(&app), NavigationSnapshot::pause_menu());
        assert_eq!(support::refusals(&app), 0);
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
        Backdrop,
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
            row("interface tour", At::interface_tour()),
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
        let groups: [ActionGroup; 1] = [("back button", &[TitleAction::Home], Shows::Back)];
        for row in rows() {
            let mut app = menu_app_at(row.at);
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
