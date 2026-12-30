//! The in-game pause menu, a dialog of the interface kit.
//!
//! The dialog exists while the pause menu does: `OnEnter(Overlay::PauseMenu)` builds it and
//! `DespawnOnExit(Overlay::PauseMenu)` removes it, so every way out of the menu (Resume, the
//! settings, the main menu, the reducer's own moves) takes it away with no code here. The
//! rows carry a [`TitleAction`], and the systems of `observer_title::TitleControlsPlugin` carry
//! them out and keep their availability.
//!
//! The keyboard belongs to the dialog while it is open. The module remembers which entity had
//! it before the pause and hands it back when the game goes live again.

use babylon_interface::kit::dialog::{self, DialogBackdrop, MenuDialogSpec};
use babylon_interface::kit::{MenuListSpec, MenuRowSpec};
use babylon_interface::theme::{InterfaceFonts, Theme, SIZE_DIALOG};
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::prelude::*;
use bevy::state::state_scoped::DespawnOnExit;
use bevy::ui_widgets::RequestClose;

use crate::decision_surface::SurfaceId;
use crate::kit_surface::KitSurface;
use crate::navigation::{Overlay, Screen};
use crate::observer_focus::ObserverFocusWorld;
use crate::observer_io::ObserverSet;
use crate::observer_title::{Standing, TitleAction, TitleControlsPlugin, TitleInput};

/// The dialog's title.
const TITLE: &str = "Campaign menu";

/// The rows of the dialog, in order, each with the action it carries.
const ROWS: [(TitleAction, &str); 4] = [
    (TitleAction::Resume, "Resume campaign"),
    (TitleAction::GameSettings, "Settings"),
    (TitleAction::MainMenu, "Main menu"),
    (TitleAction::GameQuit, "Quit game"),
];

/// The key hints in the dialog's footer, as `(key, caption)` pairs.
const HINTS: [(&str, &str); 5] = [
    ("Esc", "Resume"),
    ("Up", "Previous"),
    ("Down", "Next"),
    ("Enter", "Select"),
    ("Q", "Quit game"),
];

/// What the status line says while the game waits: there is no save to make.
const SAVED: &str = "Every finished period is already saved, so you can stop here.";

/// The root of the pause dialog.
#[derive(Component)]
struct PauseDialog;

/// The status line of the pause dialog: the only `DialogStatus` this module paints.
#[derive(Component)]
struct PauseStatus;

/// The entity that had the keyboard when the pause menu opened, if any.
#[derive(Resource, Default)]
struct KeyboardBeforePause(Option<Entity>);

/// Remembers which entity has the keyboard as the pause menu opens over the live world.
///
/// It runs in the move from the live world to the pause menu, before the dialog is spawned: the
/// dialog's first focus takes the keyboard when the commands that spawn it are applied. Coming
/// back from the settings does not run it, because the keyboard is in the settings then.
fn remember_keyboard(focus: Res<InputFocus>, mut before: ResMut<KeyboardBeforePause>) {
    before.0 = focus.get();
}

/// Forgets the remembered entity: the pause menu was left for the settings or the title.
fn forget_keyboard(mut before: ResMut<KeyboardBeforePause>) {
    before.0 = None;
}

/// Hands the keyboard back as the game goes live again: to the entity that had it before the
/// pause when that still exists, else to the world.
fn return_keyboard(
    mut before: ResMut<KeyboardBeforePause>,
    existing: Query<Entity>,
    mut focus: ResMut<InputFocus>,
    mut commands: Commands,
) {
    match before.0.take().filter(|entity| existing.contains(*entity)) {
        Some(entity) => focus.set(entity, FocusCause::Navigated),
        None => commands.trigger(ObserverFocusWorld),
    }
}

/// Spawns the dialog.
fn spawn_dialog(
    mut commands: Commands,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
    standing: Standing,
) {
    let sentence = standing.sentence();
    let rows: Vec<MenuRowSpec> = ROWS
        .iter()
        .map(|(action, caption)| {
            let row = MenuRowSpec::new(caption);
            match standing.refusal(*action, &sentence) {
                Some(reason) => row.unavailable(&reason),
                None => row,
            }
        })
        .collect();
    let list = MenuListSpec::new(rows);
    let slots = dialog::menu_dialog(
        &mut commands,
        &theme,
        &fonts,
        &MenuDialogSpec {
            title: TITLE,
            backdrop: DialogBackdrop::Scrim,
            width: SIZE_DIALOG,
            list: &list,
            hints: &HINTS,
        },
    );
    for (row, (action, _)) in slots.list.rows.iter().zip(ROWS) {
        commands.entity(*row).insert(action);
    }
    commands
        .entity(slots.status)
        .insert((PauseStatus, Text::new(status_words(&standing))));
    // A dialog's root is a UI root. It takes no camera component: a root with none is drawn by
    // the camera that carries `IsDefaultUiCamera`, the client's own UI camera.
    commands.entity(slots.root).insert((
        PauseDialog,
        KitSurface(SurfaceId::ObserverShell),
        DespawnOnExit(Overlay::PauseMenu),
    ));
}

/// Resumes when the kit reports that Escape was pressed with the keyboard inside the dialog.
fn close_requested(
    close: On<RequestClose>,
    dialogs: Query<(), With<PauseDialog>>,
    mut input: TitleInput,
) {
    if dialogs.contains(close.source) {
        input.activate(TitleAction::Resume);
    }
}

/// The status sentence, or that the finished turns are saved while it is empty. The number of the game's dice follows:
/// typed in the settings, it starts the same game again.
fn status_words(standing: &Standing) -> String {
    let sentence = standing.sentence();
    let first = if sentence.is_empty() {
        SAVED
    } else {
        &sentence
    };
    standing.dice().map_or_else(
        || first.to_owned(),
        |dice| {
            let stop = if first.ends_with(['.', '!', '?']) {
                ""
            } else {
                "."
            };
            format!("{first}{stop} This game's dice number is {dice}.")
        },
    )
}

/// Writes the status line under the list.
fn paint_status(standing: Standing, mut status: Query<&mut Text, With<PauseStatus>>) {
    let sentence = status_words(&standing);
    for mut text in &mut status {
        text.set_if_neq(Text::new(sentence.as_str()));
    }
}

/// Installs the pause menu's dialog.
pub(crate) struct PauseMenuPlugin;

impl Plugin for PauseMenuPlugin {
    fn build(&self, app: &mut App) {
        TitleControlsPlugin::ensure(app);
        app.init_resource::<KeyboardBeforePause>()
            .add_systems(
                OnTransition {
                    exited: Overlay::None,
                    entered: Overlay::PauseMenu,
                },
                remember_keyboard,
            )
            .add_systems(OnEnter(Overlay::PauseMenu), spawn_dialog)
            .add_systems(
                OnTransition {
                    exited: Overlay::PauseMenu,
                    entered: Overlay::None,
                },
                return_keyboard,
            )
            .add_systems(OnEnter(Overlay::Settings), forget_keyboard)
            .add_systems(OnExit(Screen::InGame), forget_keyboard)
            .add_observer(close_requested)
            .add_systems(Update, paint_status.in_set(ObserverSet::Paint));
    }
}

#[cfg(test)]
mod tests {
    use babylon_interface::kit::{DialogRoot, DialogStatus, MenuList, MenuRow, RowUnavailable};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::input::keyboard::{Key, KeyboardInput};
    use bevy::input::ButtonState;
    use bevy::input_focus::tab_navigation::TabGroup;
    use bevy::ui_widgets::Activate;
    use bevy::window::PrimaryWindow;

    use super::*;
    use crate::decision_surface::DeclaredSurface;
    use crate::kit_surface::support;
    use crate::navigation::support as navigation_support;
    use crate::navigation::{Launch, Navigate, NavigationSnapshot, TitleMenu};
    use crate::observer::ObserverSession;
    use crate::observer_controls::{self, ControlAvailability};
    use crate::observer_focus::{ObserverFocusPlugin, ObserverFocusPolicy, ObserverKeyboardClaim};
    use crate::observer_title;
    use crate::observer_ui::{ObserverCommand, ObserverMenu, ObserverUiState};

    const CAPTIONS: [&str; 4] = ["Resume campaign", "Settings", "Main menu", "Quit game"];

    /// How many times the world was handed the keys.
    #[derive(Resource, Default)]
    struct WorldKeys(u32);

    /// The sources of the `RequestClose` triggers the kit sent.
    #[derive(Resource, Default)]
    struct CloseRequests(Vec<Entity>);

    /// How many `ObserverCommand::Menu` the keys and rows wrote.
    #[derive(Resource, Default)]
    struct MenuCommands(u32);

    /// The kit app with the pause menu's plugin, a window and one frame run.
    fn pause_app(session: ObserverSession) -> App {
        let mut app = support::kit_app();
        app.insert_resource(session)
            .init_resource::<WorldKeys>()
            .add_message::<ObserverCommand>()
            .add_observer(|_: On<ObserverFocusWorld>, mut keys: ResMut<WorldKeys>| keys.0 += 1)
            .add_plugins(PauseMenuPlugin);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.update();
        app
    }

    fn app_at(session: ObserverSession, at: NavigationSnapshot) -> App {
        let mut app = pause_app(session);
        navigation_support::put_at(&mut app, at);
        app.update();
        app
    }

    /// The pause app with the title's keys, and a stand-in for the runtime that toggles the
    /// pause on `ObserverCommand::Menu` and counts them.
    fn keys_app(session: ObserverSession) -> App {
        let mut app = pause_app(session);
        app.init_resource::<ObserverKeyboardClaim>()
            .init_resource::<MenuCommands>()
            .add_systems(Update, observer_title::keyboard.in_set(ObserverSet::Input))
            .add_systems(
                Update,
                (|mut commands: MessageReader<ObserverCommand>,
                  mut counted: ResMut<MenuCommands>,
                  mut navigate: MessageWriter<Navigate>| {
                    for command in commands.read() {
                        if *command == ObserverCommand::Menu {
                            counted.0 += 1;
                            navigate.write(Navigate::TogglePause);
                        }
                    }
                })
                .in_set(ObserverSet::Receive),
            );
        navigation_support::put_at(&mut app, NavigationSnapshot::pause_menu());
        app.update();
        app.update();
        app
    }

    fn press(app: &mut App, key_code: KeyCode, logical_key: Key) {
        let window = app
            .world_mut()
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .single(app.world())
            .expect("the app has one window");
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window,
        });
        app.update();
    }

    fn dialogs(app: &mut App) -> usize {
        let world = app.world_mut();
        world
            .query_filtered::<(), With<DialogRoot>>()
            .iter(world)
            .count()
    }

    fn rows(app: &mut App) -> Vec<Entity> {
        let world = app.world_mut();
        let list = world
            .query_filtered::<Entity, With<MenuList>>()
            .single(world)
            .expect("the dialog has one menu list");
        world
            .get::<Children>(list)
            .expect("a list has children")
            .iter()
            .filter(|child| world.get::<MenuRow>(*child).is_some())
            .collect()
    }

    fn caption(app: &App, row: Entity) -> String {
        let world = app.world();
        world
            .get::<Children>(row)
            .expect("a row has children")
            .iter()
            .find_map(|child| world.get::<Text>(child))
            .expect("a row shows its caption")
            .0
            .clone()
    }

    fn row_named(app: &mut App, name: &str) -> Entity {
        rows(app)
            .into_iter()
            .find(|row| caption(app, *row) == name)
            .expect("the dialog lists the row")
    }

    fn unavailable(app: &mut App) -> Vec<bool> {
        rows(app)
            .into_iter()
            .map(|row| app.world().get::<RowUnavailable>(row).is_some())
            .collect()
    }

    fn status(app: &mut App) -> String {
        let world = app.world_mut();
        world
            .query_filtered::<&Text, With<DialogStatus>>()
            .single(world)
            .expect("the dialog has one status line")
            .0
            .clone()
    }

    fn sent(app: &mut App) -> Vec<ObserverCommand> {
        app.world_mut()
            .resource_mut::<Messages<ObserverCommand>>()
            .drain()
            .collect()
    }

    fn focus(app: &App) -> Option<Entity> {
        app.world().resource::<InputFocus>().get()
    }

    fn failed_session() -> ObserverSession {
        let mut session = navigation_support::continuable_session();
        assert!(session.begin_advance().is_some());
        session.fail("Period acknowledgment was lost. Reopen the campaign.".into());
        session
    }

    #[test]
    fn the_dialog_exists_at_the_pause_menu_and_nowhere_else() {
        let mut walker = pause_app(navigation_support::continuable_session());
        for at in navigation_support::positions() {
            let expected = usize::from(at == NavigationSnapshot::pause_menu());
            let mut app = app_at(navigation_support::continuable_session(), at);
            assert_eq!(dialogs(&mut app), expected, "entered directly at {at:?}");
            navigation_support::put_at(&mut walker, at);
            walker.update();
            assert_eq!(dialogs(&mut walker), expected, "walked to {at:?}");
        }
    }

    #[test]
    fn a_status_line_outside_the_pause_dialog_is_left_alone() {
        let mut app = app_at(
            navigation_support::continuable_session(),
            NavigationSnapshot::in_game(),
        );
        let other = app
            .world_mut()
            .spawn((DialogStatus, Text::new("other")))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<Text>(other).map(|text| text.0.as_str()),
            Some("other")
        );
        // At the pause menu the dialog's own status line is still painted (also pinned by
        // `a_failed_session_shows_its_sentence_and_keeps_main_menu_and_quit`).
        navigation_support::put_at(&mut app, NavigationSnapshot::pause_menu());
        app.update();
        assert_eq!(
            app.world().get::<Text>(other).map(|text| text.0.as_str()),
            Some("other")
        );
        let own: Vec<String> = app
            .world_mut()
            .query_filtered::<(Entity, &Text), With<DialogStatus>>()
            .iter(app.world())
            .filter(|(entity, _)| *entity != other)
            .map(|(_, text)| text.0.clone())
            .collect();
        assert_eq!(own, [SAVED], "the dialog's own line is painted");
    }

    #[test]
    fn the_dialog_tells_the_number_of_the_games_dice() {
        let mut session = navigation_support::continuable_session();
        session.seed = Some(482_913);
        let mut app = app_at(session, NavigationSnapshot::pause_menu());
        assert_eq!(
            status(&mut app),
            format!("{SAVED} This game's dice number is 482913.")
        );
    }

    #[test]
    fn the_dialog_lists_four_rows_with_todays_captions() {
        let mut app = app_at(
            navigation_support::continuable_session(),
            NavigationSnapshot::pause_menu(),
        );
        let found: Vec<String> = rows(&mut app)
            .into_iter()
            .map(|row| caption(&app, row))
            .collect();
        assert_eq!(found, CAPTIONS);
        let actions: Vec<TitleAction> = rows(&mut app)
            .into_iter()
            .map(|row| *app.world().get::<TitleAction>(row).expect("an action"))
            .collect();
        assert_eq!(
            actions,
            [
                TitleAction::Resume,
                TitleAction::GameSettings,
                TitleAction::MainMenu,
                TitleAction::GameQuit,
            ]
        );
        assert_eq!(unavailable(&mut app), [false; 4]);
        assert_eq!(status(&mut app), SAVED);
    }

    #[test]
    fn each_row_sends_what_its_action_sent() {
        let table: [(&str, Vec<ObserverCommand>, NavigationSnapshot); 4] = [
            (
                "Resume campaign",
                vec![ObserverCommand::Menu],
                NavigationSnapshot::pause_menu(),
            ),
            ("Settings", vec![], NavigationSnapshot::game_settings()),
            ("Main menu", vec![], NavigationSnapshot::title_home()),
            (
                "Quit game",
                vec![ObserverCommand::Quit],
                NavigationSnapshot::pause_menu(),
            ),
        ];
        for (name, commands, position) in table {
            let mut app = app_at(
                navigation_support::continuable_session(),
                NavigationSnapshot::pause_menu(),
            );
            let row = row_named(&mut app, name);
            app.world_mut().trigger(Activate { entity: row });
            assert_eq!(sent(&mut app), commands, "{name}: commands");
            app.update();
            assert_eq!(navigation_support::position(&app), position, "{name}");
            assert_eq!(navigation_support::refusals(&app), 0, "{name}");
        }
    }

    #[test]
    fn one_escape_in_the_dialog_resumes_exactly_once() {
        let mut app = keys_app(navigation_support::continuable_session());
        assert!(focus(&app).is_some(), "the dialog holds the keyboard");
        let dialog = app
            .world_mut()
            .query_filtered::<Entity, With<PauseDialog>>()
            .single(app.world())
            .expect("the pause menu has its dialog");
        app.init_resource::<CloseRequests>().add_observer(
            |close: On<RequestClose>, mut requests: ResMut<CloseRequests>| {
                requests.0.push(close.source);
            },
        );
        press(&mut app, KeyCode::Escape, Key::Escape);
        // Only the kit's path sends the request: the client's own Escape branch sends none.
        assert_eq!(app.world().resource::<CloseRequests>().0, [dialog]);
        assert_eq!(app.world().resource::<MenuCommands>().0, 1);
        assert_eq!(
            navigation_support::position(&app),
            NavigationSnapshot::in_game()
        );
        app.update();
        assert_eq!(app.world().resource::<MenuCommands>().0, 1);
        assert_eq!(
            navigation_support::position(&app),
            NavigationSnapshot::in_game()
        );
        assert_eq!(dialogs(&mut app), 0);
        assert_eq!(navigation_support::refusals(&app), 0);
    }

    #[test]
    fn q_in_the_dialog_quits_the_game_once() {
        let mut app = keys_app(navigation_support::continuable_session());
        assert_eq!(dialogs(&mut app), 1);
        press(&mut app, KeyCode::KeyQ, Key::Character("q".into()));
        assert_eq!(sent(&mut app), vec![ObserverCommand::Quit]);
        app.update();
        assert_eq!(sent(&mut app), Vec::<ObserverCommand>::new());
    }

    #[test]
    fn escape_when_resume_is_unavailable_keeps_the_dialog() {
        let mut app = keys_app(failed_session());
        press(&mut app, KeyCode::Escape, Key::Escape);
        app.update();
        assert_eq!(app.world().resource::<MenuCommands>().0, 0);
        assert_eq!(
            navigation_support::position(&app),
            NavigationSnapshot::pause_menu()
        );
        assert_eq!(dialogs(&mut app), 1);
    }

    #[test]
    fn a_failed_session_shows_its_sentence_and_keeps_main_menu_and_quit() {
        let mut app = app_at(failed_session(), NavigationSnapshot::pause_menu());
        let context = app.world().resource::<ObserverSession>().context();
        let sentence = "Period acknowledgment was lost. Reopen the campaign.";
        assert_eq!(status(&mut app), sentence);
        assert_eq!(unavailable(&mut app), [true, false, false, false]);
        let resume = row_named(&mut app, "Resume campaign");
        assert_eq!(
            app.world()
                .get::<RowUnavailable>(resume)
                .map(|r| r.0.as_str()),
            Some(sentence)
        );
        app.world_mut().trigger(Activate { entity: resume });
        assert_eq!(sent(&mut app), Vec::<ObserverCommand>::new());
        let main_menu = row_named(&mut app, "Main menu");
        app.world_mut().trigger(Activate { entity: main_menu });
        app.update();
        assert_eq!(
            navigation_support::position(&app),
            NavigationSnapshot::title_home()
        );
        assert_eq!(navigation_support::refusals(&app), 0);
        // The way out of a failed session: the saved games page, the reopen control and the
        // session itself are as the failure left them.
        app.world_mut()
            .run_system_once(|mut input: TitleInput| input.activate(TitleAction::LoadGame))
            .expect("the activation runs");
        app.update();
        assert_eq!(
            navigation_support::position(&app),
            NavigationSnapshot::title(TitleMenu::SavedGames, Launch::Idle)
        );
        assert_eq!(
            observer_controls::campaign_availability(
                ObserverCommand::ReopenCampaign,
                app.world().resource::<ObserverSession>()
            ),
            ControlAvailability::Enabled
        );
        assert_eq!(sent(&mut app), Vec::<ObserverCommand>::new());
        assert_eq!(app.world().resource::<ObserverSession>().context(), context);
        assert!(app.world().resource::<ObserverSession>().advance_pending());
    }

    #[test]
    fn quit_keeps_the_dialog_with_the_closing_sentence_and_only_quit_available() {
        let mut app = app_at(
            navigation_support::continuable_session(),
            NavigationSnapshot::pause_menu(),
        );
        let quit = row_named(&mut app, "Quit game");
        app.world_mut().trigger(Activate { entity: quit });
        assert_eq!(sent(&mut app), vec![ObserverCommand::Quit]);
        app.world_mut()
            .resource_mut::<ObserverSession>()
            .quit_requested = true;
        app.update();
        assert_eq!(dialogs(&mut app), 1);
        assert_eq!(status(&mut app), "Closing game…");
        assert_eq!(unavailable(&mut app), [true, true, true, false]);
        for name in ["Resume campaign", "Settings", "Main menu"] {
            let row = row_named(&mut app, name);
            app.world_mut().trigger(Activate { entity: row });
        }
        assert_eq!(sent(&mut app), Vec::<ObserverCommand>::new());
        assert_eq!(
            navigation_support::position(&app),
            NavigationSnapshot::pause_menu()
        );
    }

    #[test]
    fn leaving_to_the_settings_or_the_title_removes_the_dialog() {
        for to in [
            NavigationSnapshot::game_settings(),
            NavigationSnapshot::title_home(),
            NavigationSnapshot::in_game(),
        ] {
            let mut app = app_at(
                navigation_support::continuable_session(),
                NavigationSnapshot::pause_menu(),
            );
            assert_eq!(dialogs(&mut app), 1);
            navigation_support::put_at(&mut app, to);
            app.update();
            assert_eq!(dialogs(&mut app), 0, "after leaving to {to:?}");
        }
        let mut app = app_at(
            navigation_support::continuable_session(),
            NavigationSnapshot::pause_menu(),
        );
        navigation_support::navigate(&mut app, Navigate::MainMenu);
        app.update();
        assert_eq!(dialogs(&mut app), 0);
        assert_eq!(
            navigation_support::position(&app).title_page(),
            Some(TitleMenu::Home)
        );
    }

    /// The app at the live game with the keyboard on a fresh entity, then at the pause menu.
    fn paused_after_holding(app: &mut App) -> Entity {
        navigation_support::put_at(app, NavigationSnapshot::in_game());
        app.update();
        let holder = app.world_mut().spawn(Node::default()).id();
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(holder, FocusCause::Navigated);
        navigation_support::put_at(app, NavigationSnapshot::pause_menu());
        app.update();
        app.update();
        holder
    }

    #[test]
    fn the_keyboard_returns_to_the_control_that_had_it() {
        let mut app = pause_app(navigation_support::continuable_session());
        let holder = paused_after_holding(&mut app);
        assert_ne!(focus(&app), Some(holder), "the dialog took the keyboard");
        navigation_support::put_at(&mut app, NavigationSnapshot::in_game());
        app.update();
        assert_eq!(focus(&app), Some(holder));
        assert_eq!(app.world().resource::<WorldKeys>().0, 0);
        // When the control is gone by then, the world has the keys.
        let holder = paused_after_holding(&mut app);
        app.world_mut().despawn(holder);
        navigation_support::put_at(&mut app, NavigationSnapshot::in_game());
        app.update();
        assert_eq!(app.world().resource::<WorldKeys>().0, 1);
    }

    #[test]
    fn the_world_has_the_keys_after_a_pause_that_began_with_none() {
        let mut app = pause_app(navigation_support::continuable_session());
        navigation_support::put_at(&mut app, NavigationSnapshot::in_game());
        app.update();
        app.world_mut().resource_mut::<InputFocus>().clear();
        navigation_support::put_at(&mut app, NavigationSnapshot::pause_menu());
        app.update();
        app.update();
        assert!(focus(&app).is_some(), "the dialog took the keyboard");
        navigation_support::put_at(&mut app, NavigationSnapshot::in_game());
        app.update();
        assert_eq!(app.world().resource::<WorldKeys>().0, 1);
    }

    #[test]
    fn the_settings_make_the_dialog_forget_the_control_that_had_the_keyboard() {
        let mut app = pause_app(navigation_support::continuable_session());
        let holder = paused_after_holding(&mut app);
        navigation_support::put_at(&mut app, NavigationSnapshot::game_settings());
        app.update();
        navigation_support::put_at(&mut app, NavigationSnapshot::pause_menu());
        app.update();
        navigation_support::put_at(&mut app, NavigationSnapshot::in_game());
        app.update();
        assert_ne!(focus(&app), Some(holder));
        assert_eq!(app.world().resource::<WorldKeys>().0, 1);
    }

    #[test]
    fn every_text_and_image_of_the_dialog_declares_the_shell_surface() {
        let mut app = app_at(
            navigation_support::continuable_session(),
            NavigationSnapshot::pause_menu(),
        );
        let world = app.world_mut();
        let shown: Vec<Option<SurfaceId>> = world
            .query_filtered::<Option<&DeclaredSurface>, Or<(With<Text>, With<ImageNode>)>>()
            .iter(world)
            .map(|declared| declared.map(|d| d.id))
            .collect();
        assert!(shown.len() > CAPTIONS.len(), "the dialog shows its parts");
        assert!(shown.iter().all(|id| *id == Some(SurfaceId::ObserverShell)));
    }

    #[test]
    fn the_focus_policy_names_no_modal_root_at_the_pause_menu() {
        let mut app = pause_app(navigation_support::continuable_session());
        app.add_plugins(ObserverFocusPlugin)
            .init_resource::<ObserverUiState>();
        crate::observer_ui::install_shell_focus_policy(&mut app);
        let menu = app
            .world_mut()
            .spawn((Node::default(), TabGroup::modal(), ObserverMenu))
            .id();
        for (at, expected) in [
            (NavigationSnapshot::pause_menu(), None),
            (NavigationSnapshot::game_settings(), Some(menu)),
        ] {
            navigation_support::put_at(&mut app, at);
            app.update();
            assert_eq!(
                app.world().resource::<ObserverFocusPolicy>().modal,
                expected,
                "at {at:?}"
            );
        }
    }
}
