//! The title's home page, built from the interface kit.
//!
//! The page exists while the title shows its home page: `OnEnter(TitleMenu::Home)` builds it and
//! `DespawnOnExit(TitleMenu::Home)` removes it. A launch that begins or fails changes the launch
//! mode and not the page, so the page stays and its rows follow the session.

use babylon_interface::kit::menu_list::{self, MenuListSpec, MenuRowSpec};
use babylon_interface::kit::plate::{self, BodyPadding, PlateSpec};
use babylon_interface::kit::{
    key_hints, ramp_rule, FirstFocus, MenuListSelection, MenuRow, PartState, RowUnavailable,
};
use babylon_interface::theme::{
    text, ColorToken, InterfaceFonts, Theme, TypeStyle, SIZE_DIALOG, SPACE_16, SPACE_24, SPACE_8,
};
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::prelude::*;
use bevy::state::state_scoped::DespawnOnExit;

use crate::decision_surface::SurfaceId;
use crate::kit_surface::KitSurface;
use crate::navigation::TitleMenu;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_title::{Standing, TitleAction, TitleControlsPlugin, TitleMenuRoot};

/// What the plate's footer says.
const SAVED_AUTOMATICALLY: &str = "Completed periods are saved automatically.";

/// The rows of the home page, in order, each with the action it carries.
const ROWS: [(TitleAction, &str); 8] = [
    (TitleAction::Continue, "Continue"),
    (TitleAction::NewGame, "New game · organize in Wayne County"),
    (
        TitleAction::MichiganControl,
        "New game · organize across Michigan",
    ),
    (TitleAction::LoadGame, "Load game"),
    (TitleAction::Campaigns, "Games to watch"),
    (TitleAction::SmallWorld, "A test economy · the small world"),
    (TitleAction::Settings, "Settings"),
    (TitleAction::Quit, "Quit"),
];

/// The key hints at the foot of the window, as `(key, caption)` pairs.
const HINTS: [(&str, &str); 6] = [
    ("Up", "Previous"),
    ("Down", "Next"),
    ("Enter", "Select"),
    ("C", "Continue"),
    ("N", "New game"),
    ("Q", "Quit"),
];

/// The status sentence under the home page's plate.
#[derive(Component)]
struct HomeStatus;

/// The home page's own menu list, which the page keeps the keyboard on.
#[derive(Component)]
struct HomeList;

/// Spawns the plate with the list of rows and returns its root.
fn spawn_menu_plate(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    standing: &Standing,
    sentence: &str,
) -> Entity {
    let rows: Vec<MenuRowSpec> = ROWS
        .iter()
        .map(|(action, caption)| {
            let row = MenuRowSpec::new(caption);
            match standing.refusal(*action, sentence) {
                Some(reason) => row.unavailable(&reason),
                None => row,
            }
        })
        .collect();
    let list = menu_list::menu_list(commands, &theme, fonts, &MenuListSpec::new(rows));
    commands.entity(list.root).insert((FirstFocus, HomeList));
    for (row, (action, _)) in list.rows.iter().zip(ROWS) {
        commands.entity(*row).insert(action);
    }
    // The body is flush, so the wrapper gives the list its space above and below.
    let around = commands
        .spawn(Node {
            padding: UiRect::vertical(Val::Px(SPACE_8)),
            ..default()
        })
        .add_child(list.root)
        .id();
    let slots = plate::plate(
        commands,
        &theme,
        fonts,
        PlateSpec {
            title: Some("Main menu"),
            state: PartState::Neutral,
            body: BodyPadding::Flush,
            footer: true,
        },
    );
    commands.entity(slots.body).add_child(around);
    if let Some(footer) = slots.footer {
        let saved = commands
            .spawn(text::text(
                &theme,
                fonts,
                TypeStyle::BodySm,
                ColorToken::InkMuted,
                SAVED_AUTOMATICALLY,
            ))
            .id();
        commands.entity(footer).add_child(saved);
    }
    commands
        .entity(slots.root)
        .insert(TabGroup::modal())
        .entry::<Node>()
        .and_modify(|mut node| {
            node.width = Val::Px(SIZE_DIALOG);
            node.flex_shrink = 0.0;
        });
    slots.root
}

/// Spawns the key hints for the foot of the page's column: whatever room the status sentence leaves is above
/// them, and a sentence of two lines pushes them down.
fn spawn_hints(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    let hints = key_hints::key_hints(commands, &theme, fonts, &HINTS);
    commands
        .entity(hints)
        .insert(KitSurface(SurfaceId::TitleLockup))
        .entry::<Node>()
        .and_modify(|mut node| {
            node.margin = UiRect::top(Val::Auto);
            node.padding = UiRect::top(Val::Px(SPACE_8));
            node.flex_shrink = 0.0;
        });
    hints
}

/// Spawns the page: the column with the title, the plate and the status sentence, and the
/// key hints at the foot of the window.
fn spawn_home_page(
    mut commands: Commands,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
    standing: Standing,
) {
    let sentence = standing.sentence();
    let status_line = standing.status_line();
    let plate = spawn_menu_plate(&mut commands, *theme, &fonts, &standing, &sentence);
    let title = commands
        .spawn(text::text(
            &theme,
            &fonts,
            TypeStyle::GameTitle,
            ColorToken::Ink,
            "BABYLON",
        ))
        .id();
    let subtitle = commands
        .spawn(text::text(
            &theme,
            &fonts,
            TypeStyle::GameSubtitle,
            ColorToken::InkMuted,
            "THE FALL OF AMERICA",
        ))
        .id();
    let rule = ramp_rule::ramp_rule(&mut commands, &theme);
    let rule_slot = commands
        .spawn(Node {
            width: Val::Px(SIZE_DIALOG),
            margin: UiRect::vertical(Val::Px(SPACE_16)),
            flex_shrink: 0.0,
            ..default()
        })
        .add_child(rule)
        .id();
    let status = commands
        .spawn((
            HomeStatus,
            text::text(
                &theme,
                &fonts,
                TypeStyle::BodySm,
                ColorToken::InkMuted,
                &status_line,
            ),
            Node {
                // Eight rows leave little room above the key hints at the smallest window, so the
                // status sentence sits close under the plate.
                margin: UiRect::top(Val::Px(SPACE_8)),
                max_width: Val::Px(SIZE_DIALOG),
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .id();
    let hints = spawn_hints(&mut commands, *theme, &fonts);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(56),
                right: percent(6),
                top: percent(13),
                bottom: Val::Px(SPACE_24),
                flex_direction: FlexDirection::Column,
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition::default(),
            ZIndex(20),
            TitleMenuRoot,
            KitSurface(SurfaceId::TitleLockup),
            DespawnOnExit(TitleMenu::Home),
        ))
        .add_children(&[title, subtitle, rule_slot, plate, status, hints]);
}

/// Writes the status sentence under the plate.
fn paint_status(standing: Standing, mut status: Query<&mut Text, With<HomeStatus>>) {
    let sentence = standing.status_line();
    for mut text in &mut status {
        text.set_if_neq(Text::new(sentence.as_str()));
    }
}

/// Puts the keyboard back on the home page's list when nothing holds it.
///
/// The page opens with the keyboard on its list (`FirstFocus`), but the client's own focus code
/// clears focus when a modal menu closes in the frame after the page was built, and the page
/// has no modal root of its own to restore it: the title has no world to hand the keys to.
/// Only the home page's own list takes the keyboard, and the system does nothing while the page
/// does not exist. It leaves the focus ring alone: a click that cleared the focus does not
/// bring the ring back.
fn keep_focus_on_list(lists: Query<Entity, With<HomeList>>, mut focus: ResMut<InputFocus>) {
    if focus.get().is_some() {
        return;
    }
    if let Ok(list) = lists.single() {
        focus.set(list, FocusCause::Navigated);
    }
}

/// Where the selection was put while its own row could not run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PutAside {
    /// Continue can run, or the page is not there.
    #[default]
    No,
    /// Continue cannot run, and the list has not moved its selection yet.
    Leaving,
    /// Continue cannot run, and the list moved its selection to this row.
    At(Entity),
}

/// Gives the selection back to Continue when it can run, unless the player has moved it. A player
/// with no saved game gets New Game in its place.
///
/// A campaign takes a minute to open. Until it has, Continue cannot run and the list puts its
/// selection on the first row that can. A player who waited and then presses Enter means Continue.
/// A player who chose another row keeps it.
fn give_the_selection_back(
    rows: Query<(Entity, &TitleAction, Has<RowUnavailable>), With<MenuRow>>,
    mut lists: Query<&mut MenuListSelection, With<HomeList>>,
    session: Res<ObserverSession>,
    mut aside: Local<PutAside>,
) {
    let meant = if session.is_placeholder() {
        TitleAction::NewGame
    } else {
        TitleAction::Continue
    };
    let first = rows.iter().find(|(_, action, _)| **action == meant);
    let (Some((row, _, unavailable)), Ok(mut selection)) = (first, lists.single_mut()) else {
        *aside = PutAside::No;
        return;
    };
    *aside = match (*aside, unavailable) {
        (PutAside::No, true) if selection.0 == Some(row) => PutAside::Leaving,
        (PutAside::No, true) => selection.0.map_or(PutAside::Leaving, PutAside::At),
        (PutAside::Leaving, true) => match selection.0 {
            Some(at) if at != row => PutAside::At(at),
            _ => PutAside::Leaving,
        },
        (at @ PutAside::At(_), true) => at,
        (PutAside::At(at), false) => {
            if selection.0 == Some(at) {
                selection.0 = Some(row);
            }
            PutAside::No
        }
        (_, false) => PutAside::No,
    };
}

/// Installs the title's home page.
pub(crate) struct TitleHomePlugin;

impl Plugin for TitleHomePlugin {
    fn build(&self, app: &mut App) {
        TitleControlsPlugin::ensure(app);
        app.add_systems(OnEnter(TitleMenu::Home), spawn_home_page)
            .add_systems(
                Update,
                (keep_focus_on_list, give_the_selection_back, paint_status)
                    .in_set(ObserverSet::Paint),
            );
    }
}

#[cfg(test)]
mod tests {
    use babylon_interface::kit::{DialogRoot, KeyHints, MenuList};
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::runtime_session::RuntimeSessionErrorCode;
    use bevy::ecs::system::RunSystemOnce as _;
    use bevy::input_focus::InputFocusVisible;
    use bevy::ui_widgets::Activate;
    use bevy::window::PrimaryWindow;
    use uuid::Uuid;

    use super::*;
    use crate::decision_surface::DeclaredSurface;
    use crate::kit_surface::support;
    use crate::navigation::support as navigation_support;
    use crate::navigation::{Launch, Navigate, Navigation, NavigationSnapshot, TitlePage};
    use crate::observer::{FirstLaunch, SessionPhase};
    use crate::observer_focus::{ObserverFocusPlugin, ObserverFocusPolicy, ObserverFocusTarget};
    use crate::observer_progress::OperationProgress;
    use crate::observer_title::{self, OpenSmallWorld};
    use crate::observer_ui::{ObserverCommand, ObserverFrame, ObserverMenu, ObserverUiState};
    use crate::pause_menu::PauseMenuPlugin;

    const CAPTIONS: [&str; 8] = [
        "Continue",
        "New game · organize in Wayne County",
        "New game · organize across Michigan",
        "Load game",
        "Games to watch",
        "A test economy · the small world",
        "Settings",
        "Quit",
    ];

    fn fresh_session() -> ObserverSession {
        ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(1)))
    }

    /// The kit app with the home page's plugin and one frame run.
    fn home_app(session: ObserverSession) -> App {
        let mut app = support::kit_app();
        app.insert_resource(session)
            .add_message::<ObserverCommand>()
            .add_plugins(TitleHomePlugin);
        app.update();
        app
    }

    fn app_at(session: ObserverSession, at: NavigationSnapshot) -> App {
        let mut app = home_app(session);
        navigation_support::put_at(&mut app, at);
        app.update();
        app
    }

    /// The home app with the client's focus code and the shell's focus policy, and a menu root
    /// with one target that the policy names at every page but the home page.
    fn focus_app(session: ObserverSession, at: NavigationSnapshot) -> (App, Entity) {
        let mut app = support::kit_app();
        app.add_plugins(ObserverFocusPlugin)
            .insert_resource(session)
            .init_resource::<ObserverUiState>()
            .init_resource::<ObserverFrame>()
            .add_message::<ObserverCommand>()
            .add_plugins(TitleHomePlugin);
        crate::observer_ui::install_shell_focus_policy(&mut app);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let menu_target = app
            .world_mut()
            .spawn((Node::default(), TabGroup::modal(), ObserverMenu))
            .with_child((Node::default(), ObserverFocusTarget::action(None)))
            .id();
        app.update();
        navigation_support::put_at(&mut app, at);
        app.update();
        (app, menu_target)
    }

    fn roots(app: &mut App) -> Vec<Entity> {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<TitleMenuRoot>>()
            .iter(world)
            .collect()
    }

    fn list(app: &mut App) -> Entity {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<MenuList>>()
            .single(world)
            .expect("the home page has one menu list")
    }

    fn rows(app: &mut App) -> Vec<Entity> {
        let list = list(app);
        let world = app.world();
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
            .expect("the page lists the row")
    }

    fn unavailable(app: &mut App) -> Vec<bool> {
        rows(app)
            .into_iter()
            .map(|row| app.world().get::<RowUnavailable>(row).is_some())
            .collect()
    }

    fn selected(app: &mut App) -> Option<Entity> {
        let list = list(app);
        app.world().get::<MenuListSelection>(list).and_then(|s| s.0)
    }

    fn sent(app: &mut App) -> Vec<ObserverCommand> {
        app.world_mut()
            .resource_mut::<Messages<ObserverCommand>>()
            .drain()
            .collect()
    }

    #[test]
    fn the_home_page_exists_at_the_titles_home_and_nowhere_else() {
        let mut walker = home_app(navigation_support::continuable_session());
        for at in navigation_support::positions() {
            let expected = usize::from(at.title_page() == Some(TitleMenu::Home));
            let mut app = app_at(navigation_support::continuable_session(), at);
            assert_eq!(
                roots(&mut app).len(),
                expected,
                "entered directly at {at:?}"
            );
            navigation_support::put_at(&mut walker, at);
            walker.update();
            assert_eq!(roots(&mut walker).len(), expected, "walked to {at:?}");
        }
    }

    /// The status sentence may take two lines. The key hints follow it in the page's own column, and neither gives
    /// up its height, so they never lie over each other.
    #[test]
    fn the_key_hints_follow_the_status_sentence_in_the_pages_column() {
        let mut app = app_at(
            navigation_support::continuable_session(),
            NavigationSnapshot::title_home(),
        );
        let root = roots(&mut app)[0];
        let world = app.world();
        let column = world.get::<Children>(root).expect("the page has a column");
        let at = |found: fn(&World, Entity) -> bool| {
            column
                .iter()
                .position(|child| found(world, child))
                .expect("the column holds it")
        };
        let status = at(|world, child| world.get::<HomeStatus>(child).is_some());
        let hints = at(|world, child| world.get::<KeyHints>(child).is_some());
        assert_eq!((status + 1, hints + 1), (hints, column.len()));
        for part in [status, hints] {
            let node = world.get::<Node>(column[part]).expect("laid out");
            assert_eq!(node.position_type, PositionType::Relative);
            assert!(node.flex_shrink.abs() < f32::EPSILON);
        }
    }

    #[test]
    fn the_page_lists_eight_rows_in_todays_order_with_todays_captions() {
        let mut app = app_at(
            navigation_support::continuable_session(),
            NavigationSnapshot::title_home(),
        );
        let found: Vec<String> = rows(&mut app)
            .into_iter()
            .map(|row| caption(&app, row))
            .collect();
        assert_eq!(found, CAPTIONS);
        let actions: Vec<TitleAction> = rows(&mut app)
            .into_iter()
            .map(|row| {
                *app.world()
                    .get::<TitleAction>(row)
                    .expect("a row has its action")
            })
            .collect();
        assert_eq!(
            actions,
            [
                TitleAction::Continue,
                TitleAction::NewGame,
                TitleAction::MichiganControl,
                TitleAction::LoadGame,
                TitleAction::Campaigns,
                TitleAction::SmallWorld,
                TitleAction::Settings,
                TitleAction::Quit,
            ]
        );
    }

    #[test]
    fn each_row_sends_what_its_action_sent() {
        let table: [(&str, Vec<ObserverCommand>, NavigationSnapshot); 8] = [
            (
                "Continue",
                vec![ObserverCommand::Menu],
                NavigationSnapshot::title_home(),
            ),
            (
                "New game · organize in Wayne County",
                vec![ObserverCommand::NewNationalCampaign],
                NavigationSnapshot::title_home(),
            ),
            (
                "New game · organize across Michigan",
                vec![ObserverCommand::NewOrganizerCampaign],
                NavigationSnapshot::title_home(),
            ),
            (
                "A test economy · the small world",
                vec![],
                NavigationSnapshot::title_home(),
            ),
            (
                "Load game",
                vec![],
                NavigationSnapshot::title(TitleMenu::SavedGames, Launch::Idle),
            ),
            (
                "Games to watch",
                vec![],
                NavigationSnapshot::title(TitleMenu::Campaigns, Launch::Idle),
            ),
            (
                "Settings",
                vec![],
                NavigationSnapshot::title(TitleMenu::Settings, Launch::Idle),
            ),
            (
                "Quit",
                vec![ObserverCommand::Quit],
                NavigationSnapshot::title_home(),
            ),
        ];
        for (name, commands, position) in table {
            let mut app = app_at(
                navigation_support::continuable_session(),
                NavigationSnapshot::title_home(),
            );
            let row = row_named(&mut app, name);
            app.world_mut().trigger(Activate { entity: row });
            assert_eq!(sent(&mut app), commands, "{name}: commands");
            app.update();
            assert_eq!(navigation_support::position(&app), position, "{name}");
            assert_eq!(navigation_support::refusals(&app), 0, "{name}");
        }
    }

    /// Opens of the small world, counted by the test's observer.
    #[derive(Resource, Default)]
    struct SmallWorldOpened(u32);

    #[test]
    fn the_small_world_row_opens_it_once_and_sends_no_command() {
        let mut app = app_at(
            navigation_support::continuable_session(),
            NavigationSnapshot::title_home(),
        );
        app.init_resource::<SmallWorldOpened>().add_observer(
            |_event: On<OpenSmallWorld>, mut opened: ResMut<SmallWorldOpened>| {
                opened.0 += 1;
            },
        );
        let row = row_named(&mut app, "A test economy · the small world");
        app.world_mut().trigger(Activate { entity: row });
        app.update();
        assert_eq!(app.world().resource::<SmallWorldOpened>().0, 1);
        assert_eq!(sent(&mut app), vec![]);
    }

    #[test]
    fn rows_follow_the_session() {
        let mut quitting = navigation_support::continuable_session();
        quitting.quit_requested = true;
        // Which of the eight rows are unavailable, in the page's order.
        let mut unadmitted = navigation_support::continuable_session();
        unadmitted.foundation_digest = None;
        let table: [(&str, ObserverSession, NavigationSnapshot, [bool; 8], &str); 5] = [
            (
                "no campaign yet",
                fresh_session(),
                NavigationSnapshot::title_home(),
                [true, false, false, false, false, false, false, false],
                "Opening your game…",
            ),
            (
                "a campaign nothing admitted",
                unadmitted,
                NavigationSnapshot::title_home(),
                [true, false, false, false, false, false, false, false],
                "Not available now",
            ),
            (
                "a campaign that can continue",
                navigation_support::continuable_session(),
                NavigationSnapshot::title_home(),
                [false; 8],
                "",
            ),
            (
                "a launch pending",
                navigation_support::continuable_session(),
                NavigationSnapshot::launching(),
                [true, true, true, false, false, false, false, false],
                "Starting your game…",
            ),
            (
                "quit requested",
                quitting,
                NavigationSnapshot::title_home(),
                [true, true, true, true, true, true, true, false],
                "Closing game…",
            ),
        ];
        for (name, session, at, expected, reason) in table {
            let mut app = app_at(session, at);
            assert_eq!(unavailable(&mut app), expected, "{name}");
            if let Some(row) = rows(&mut app)
                .into_iter()
                .find(|row| app.world().get::<RowUnavailable>(*row).is_some())
            {
                assert_eq!(
                    app.world().get::<RowUnavailable>(row).map(|r| r.0.as_str()),
                    Some(reason),
                    "{name}: the reason"
                );
            }
        }
    }

    fn focus_and_visible(app: &App) -> (Option<Entity>, bool) {
        (
            app.world().resource::<InputFocus>().get(),
            app.world().resource::<InputFocusVisible>().0,
        )
    }

    #[test]
    fn the_keyboard_is_on_the_list_when_the_page_opens() {
        let (mut app, _) = focus_app(
            navigation_support::continuable_session(),
            NavigationSnapshot::title_home(),
        );
        app.update();
        let list = list(&mut app);
        assert_eq!(focus_and_visible(&app), (Some(list), true));
    }

    #[test]
    fn coming_back_builds_one_fresh_page_with_the_keyboard_on_the_list() {
        let (mut app, menu_target) = focus_app(
            navigation_support::continuable_session(),
            NavigationSnapshot::title_home(),
        );
        let first = list(&mut app);
        navigation_support::navigate(&mut app, Navigate::OpenTitlePage(TitlePage::SavedGames));
        app.update();
        app.update();
        assert_eq!(roots(&mut app).len(), 0);
        assert_eq!(
            app.world().resource::<ObserverFocusPolicy>().modal,
            Some(menu_target)
        );
        navigation_support::navigate(&mut app, Navigate::Back);
        app.update();
        app.update();
        assert_eq!(roots(&mut app).len(), 1, "one fresh page");
        let fresh = list(&mut app);
        assert_ne!(fresh, first, "the page was built again");
        assert_eq!(focus_and_visible(&app), (Some(fresh), true));
        // From the pause menu, with the main menu.
        navigation_support::put_at(&mut app, NavigationSnapshot::pause_menu());
        app.update();
        app.update();
        assert_eq!(roots(&mut app).len(), 0);
        navigation_support::navigate(&mut app, Navigate::MainMenu);
        app.update();
        app.update();
        assert_eq!(roots(&mut app).len(), 1, "one fresh page");
        let fresh = list(&mut app);
        assert_eq!(focus_and_visible(&app), (Some(fresh), true));
        assert_eq!(navigation_support::refusals(&app), 0);
    }

    /// Whether `entity` is the root of a dialog or lies inside one.
    fn inside_a_dialog(app: &App, entity: Entity) -> bool {
        let world = app.world();
        let mut at = Some(entity);
        while let Some(current) = at {
            if world.get::<DialogRoot>(current).is_some() {
                return true;
            }
            at = world.get::<ChildOf>(current).map(ChildOf::parent);
        }
        false
    }

    fn dialog_roots(app: &mut App) -> usize {
        let world = app.world_mut();
        world
            .query_filtered::<(), With<DialogRoot>>()
            .iter(world)
            .count()
    }

    #[test]
    fn both_kit_surfaces_hand_the_keyboard_on_through_the_game_the_pause_and_the_title() {
        let (mut app, _menu_target) = focus_app(
            navigation_support::continuable_session(),
            NavigationSnapshot::in_game(),
        );
        app.add_plugins(PauseMenuPlugin);
        app.update();
        assert_eq!(dialog_roots(&mut app), 0, "the live game has no dialog");
        for intent in [Navigate::TogglePause, Navigate::OpenGameSettings] {
            navigation_support::navigate(&mut app, intent);
            app.update();
            app.update();
        }
        assert_eq!(dialog_roots(&mut app), 0, "the settings have no dialog");
        navigation_support::navigate(&mut app, Navigate::Back);
        app.update();
        app.update();
        assert_eq!(dialog_roots(&mut app), 1, "one dialog at the pause menu");
        let held = app.world().resource::<InputFocus>().get();
        assert!(
            held.is_some_and(|entity| inside_a_dialog(&app, entity)),
            "the keyboard is inside the dialog, not on {held:?}"
        );
        navigation_support::navigate(&mut app, Navigate::MainMenu);
        app.update();
        app.update();
        assert_eq!(dialog_roots(&mut app), 0, "no dialog at the title");
        assert_eq!(roots(&mut app).len(), 1, "one home page");
        let list = list(&mut app);
        assert_eq!(focus_and_visible(&app).0, Some(list));
        assert_eq!(navigation_support::refusals(&app), 0);
    }

    /// Spawns a second kit list that carries `FirstFocus`, then clears the keyboard and the ring
    /// as a click on the illustration does.
    fn another_list_and_no_focus(app: &mut App) -> Entity {
        let other = app
            .world_mut()
            .run_system_once(
                |mut commands: Commands, theme: Res<Theme>, fonts: Res<InterfaceFonts>| {
                    let spec = MenuListSpec::new(vec![MenuRowSpec::new("Elsewhere")]);
                    let list = menu_list::menu_list(&mut commands, &theme, &fonts, &spec);
                    commands.entity(list.root).insert(FirstFocus);
                    list.root
                },
            )
            .expect("the list spawns");
        app.world_mut().flush();
        app.world_mut().resource_mut::<InputFocus>().clear();
        app.world_mut().resource_mut::<InputFocusVisible>().0 = false;
        other
    }

    #[test]
    fn only_the_home_pages_own_list_gets_the_keyboard_back_and_the_ring_stays_off() {
        let (mut app, _) = focus_app(
            navigation_support::continuable_session(),
            NavigationSnapshot::title_home(),
        );
        let home = list(&mut app);
        let other = another_list_and_no_focus(&mut app);
        assert_ne!(home, other);
        app.update();
        assert_eq!(focus_and_visible(&app), (Some(home), false));
    }

    #[test]
    fn with_no_home_page_nothing_takes_the_keyboard() {
        let (mut app, _) = focus_app(
            navigation_support::continuable_session(),
            NavigationSnapshot::pause_menu(),
        );
        assert_eq!(roots(&mut app).len(), 0);
        another_list_and_no_focus(&mut app);
        app.update();
        assert_eq!(focus_and_visible(&app), (None, false));
    }

    #[test]
    fn a_failed_launch_leaves_the_same_page_with_the_keyboard_on_the_list() {
        let (mut app, _) = focus_app(
            navigation_support::continuable_session(),
            NavigationSnapshot::launching(),
        );
        app.update();
        let page = roots(&mut app);
        let list_before = list(&mut app);
        assert_eq!(page.len(), 1);
        assert_eq!(focus_and_visible(&app), (Some(list_before), true));
        assert_eq!(
            unavailable(&mut app),
            [true, true, true, false, false, false, false, false]
        );
        let at = navigation_support::navigate(&mut app, Navigate::LaunchFailed);
        assert_eq!(at, NavigationSnapshot::title_home());
        app.update();
        app.update();
        assert_eq!(roots(&mut app), page, "the page was not rebuilt");
        assert_eq!(list(&mut app), list_before);
        assert_eq!(focus_and_visible(&app), (Some(list_before), true));
        assert_eq!(unavailable(&mut app), [false; 8]);
    }

    #[test]
    fn continue_becoming_unavailable_moves_the_selection_and_refuses_the_activation() {
        let mut app = app_at(
            navigation_support::continuable_session(),
            NavigationSnapshot::title_home(),
        );
        let continue_row = row_named(&mut app, "Continue");
        let new_game = row_named(&mut app, "New game · organize in Wayne County");
        assert_eq!(selected(&mut app), Some(continue_row));
        app.world_mut()
            .resource_mut::<ObserverSession>()
            .foundation_digest = None;
        app.update();
        assert!(app.world().get::<RowUnavailable>(continue_row).is_some());
        assert_eq!(selected(&mut app), Some(new_game));
        app.world_mut().trigger(Activate {
            entity: continue_row,
        });
        assert_eq!(sent(&mut app), Vec::<ObserverCommand>::new());
        app.world_mut().trigger(Activate { entity: new_game });
        assert_eq!(sent(&mut app), vec![ObserverCommand::NewNationalCampaign]);
    }

    #[test]
    fn a_campaign_that_opened_gives_the_selection_back_to_continue() {
        let opened = navigation_support::continuable_session();
        let mut app = app_at(fresh_session(), NavigationSnapshot::title_home());
        app.update();
        let continue_row = row_named(&mut app, "Continue");
        let waiting = selected(&mut app);
        assert!(waiting.is_some() && waiting != Some(continue_row));
        app.insert_resource(opened);
        app.update();
        app.update();
        assert_eq!(selected(&mut app), Some(continue_row));
    }

    #[test]
    fn a_first_launch_selects_new_game_and_keeps_continue_closed() {
        let mut waiting = fresh_session();
        waiting.mark_placeholder(FirstLaunch::default());
        let mut opened = navigation_support::continuable_session();
        opened.mark_placeholder(FirstLaunch::default());
        let mut app = app_at(waiting, NavigationSnapshot::title_home());
        app.update();
        let new_game = row_named(&mut app, "New game · organize in Wayne County");
        let continue_row = row_named(&mut app, "Continue");
        app.insert_resource(opened);
        app.update();
        app.update();
        assert_eq!(selected(&mut app), Some(new_game));
        assert!(app.world().get::<RowUnavailable>(continue_row).is_some());
        app.world_mut().trigger(Activate {
            entity: continue_row,
        });
        assert_eq!(sent(&mut app), Vec::<ObserverCommand>::new());
    }

    #[test]
    fn a_player_who_chose_a_row_while_the_campaign_opened_keeps_it() {
        let opened = navigation_support::continuable_session();
        let mut app = app_at(fresh_session(), NavigationSnapshot::title_home());
        app.update();
        let settings = row_named(&mut app, "Settings");
        let list = list(&mut app);
        app.world_mut()
            .entity_mut(list)
            .insert(MenuListSelection(Some(settings)));
        app.update();
        app.insert_resource(opened);
        app.update();
        app.update();
        assert_eq!(selected(&mut app), Some(settings));
    }

    #[test]
    fn the_test_economy_is_never_what_enter_opens_while_a_launch_is_pending() {
        let mut app = app_at(
            navigation_support::continuable_session(),
            NavigationSnapshot::launching(),
        );
        app.update();
        let load = row_named(&mut app, "Load game");
        assert_eq!(selected(&mut app), Some(load));
    }

    #[test]
    fn every_text_and_image_of_the_page_declares_the_title_surface() {
        let mut app = app_at(
            navigation_support::continuable_session(),
            NavigationSnapshot::title_home(),
        );
        let world = app.world_mut();
        let shown: Vec<Option<SurfaceId>> = world
            .query_filtered::<Option<&DeclaredSurface>, Or<(With<Text>, With<ImageNode>)>>()
            .iter(world)
            .map(|declared| declared.map(|d| d.id))
            .collect();
        assert!(shown.len() > CAPTIONS.len(), "the page shows its parts");
        assert!(shown.iter().all(|id| *id == Some(SurfaceId::TitleLockup)));
    }

    #[test]
    fn the_focus_policy_names_no_modal_root_on_the_home_page() {
        for at in [
            NavigationSnapshot::title_home(),
            NavigationSnapshot::launching(),
        ] {
            let (app, _) = focus_app(navigation_support::continuable_session(), at);
            assert_eq!(app.world().resource::<ObserverFocusPolicy>().modal, None);
        }
        let (app, menu) = focus_app(
            navigation_support::continuable_session(),
            NavigationSnapshot::title(TitleMenu::SavedGames, Launch::Idle),
        );
        assert_eq!(
            app.world().resource::<ObserverFocusPolicy>().modal,
            Some(menu)
        );
    }

    #[test]
    fn the_status_sentence_is_todays_at_each_session_phase() {
        let mut failed = fresh_session();
        failed.fail("boom".into());
        let mut unreadable = fresh_session();
        unreadable.fail(RuntimeSessionErrorCode::StorageRefused.to_string());
        let mut failed_without_words = fresh_session();
        failed_without_words.phase = SessionPhase::Closed;
        failed_without_words.error = None;
        let mut closing = navigation_support::continuable_session();
        closing.quit_requested = true;
        let mut advancing = navigation_support::continuable_session();
        assert!(advancing.begin_advance().is_some());
        let mut loading = fresh_session();
        loading.phase = SessionPhase::Loading;
        let table: [(&str, ObserverSession, NavigationSnapshot, &str); 9] = [
            (
                "quit",
                closing,
                NavigationSnapshot::title_home(),
                "Closing game…",
            ),
            (
                "launch",
                navigation_support::continuable_session(),
                NavigationSnapshot::launching(),
                "Starting your game…",
            ),
            ("failed", failed, NavigationSnapshot::title_home(), "boom"),
            (
                "a save this build cannot read",
                unreadable,
                NavigationSnapshot::title_home(),
                "This save won't open. It may be from an older version.",
            ),
            (
                "closed",
                failed_without_words,
                NavigationSnapshot::title_home(),
                "Campaign unavailable. Load a saved game or start a new one.",
            ),
            (
                "advance",
                advancing,
                NavigationSnapshot::title_home(),
                "Finishing the current period…",
            ),
            (
                "loading",
                loading,
                NavigationSnapshot::title_home(),
                "Opening your game…",
            ),
            (
                "ready",
                navigation_support::continuable_session(),
                NavigationSnapshot::title_home(),
                "",
            ),
            (
                "ready on the saved games",
                navigation_support::continuable_session(),
                NavigationSnapshot::title(TitleMenu::SavedGames, Launch::Idle),
                "",
            ),
        ];
        for (name, session, at, expected) in table {
            let mut app = app_at(session, at);
            let progress = OperationProgress::default();
            let found = app
                .world_mut()
                .run_system_once(move |position: Navigation, session: Res<ObserverSession>| {
                    observer_title::status_sentence(&position, &session, Some(&progress))
                })
                .expect("the system runs");
            assert_eq!(found, expected, "{name}");
        }
    }
}
