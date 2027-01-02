//! The gallery example's window, its page and its input handling.

use bevy::app::AppExit;
use bevy::input_focus::InputFocus;
use bevy::prelude::{
    App, ButtonInput, Camera2d, Commands, DefaultPlugins, Entity, IntoScheduleConfigs, KeyCode,
    MessageWriter, PluginGroup, Query, Res, ResMut, Resource, Startup, Time, Update, Window,
    WindowPlugin, With,
};

use babylon_interface::gallery::{
    self, GalleryDialog, GalleryPage, GalleryPlugin, Options, PageRoot,
};
use babylon_interface::kit::{DialogRoot, KitPlugin};
use babylon_interface::theme::{
    InterfaceFonts, InterfaceSystems, InterfaceThemePlugin, Theme, ThemeId,
};

use super::tour::TourPlugin;

/// Seconds after which the example quits, when the command line gave one.
#[derive(Resource)]
struct ExitAfter(Option<f32>);

/// The page the example opens.
#[derive(Resource)]
struct StartPage(GalleryPage);

/// Whether a tour runs. The tour owns the input: the page keys do nothing.
#[derive(Resource)]
struct TourRunning(bool);

/// The keys that open a page, in the order of `GalleryPage::ALL`.
const PAGE_KEYS: [KeyCode; 6] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
];

/// Adds the camera and the first page.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
fn setup(
    mut commands: Commands,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
    start: Res<StartPage>,
) {
    commands.spawn(Camera2d);
    gallery::show(&mut commands, &theme, &fonts, start.0);
}

/// `T` switches the theme; `Escape` quits unless a dialog is on screen, where
/// it belongs to the dialog; the timer, when set, quits.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
fn handle_input(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    exit_after: Res<ExitAfter>,
    dialogs: Query<(), With<DialogRoot>>,
    mut theme: ResMut<Theme>,
    mut exits: MessageWriter<AppExit>,
) {
    if keys.just_pressed(KeyCode::KeyT) {
        *theme = match theme.id() {
            ThemeId::Play => Theme::observer(),
            ThemeId::Observer => Theme::play(),
        };
    }
    let timed_out = exit_after
        .0
        .is_some_and(|seconds| time.elapsed_secs() >= seconds);
    if (keys.just_pressed(KeyCode::Escape) && dialogs.is_empty()) || timed_out {
        exits.write(AppExit::Success);
    }
}

/// `1` to `4` open a page; `D` swaps the dialog on the dialogs page.
/// With a tour running the system does not run: the tour owns the input.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
fn switch_page(
    keys: Res<ButtonInput<KeyCode>>,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
    roots: Query<Entity, With<PageRoot>>,
    shown: Query<(Entity, &GalleryDialog)>,
    mut focus: ResMut<InputFocus>,
    mut commands: Commands,
) {
    if keys.just_pressed(KeyCode::KeyD) {
        gallery::swap_dialog(&mut commands, &theme, &fonts, &shown);
    }
    for (key, page) in PAGE_KEYS.into_iter().zip(GalleryPage::ALL) {
        if keys.just_pressed(key) {
            // The old page's focus goes with it.
            focus.clear();
            gallery::replace(&mut commands, &theme, &fonts, roots.iter(), page);
        }
    }
}

/// Builds the gallery app for the options: the window, the theme and kit
/// plugins, the page, the input handling and, when asked, the tour.
pub fn build_app(options: &Options) -> App {
    let mut app = App::new();
    app.insert_resource(options.theme)
        .insert_resource(ExitAfter(options.exit_after))
        .insert_resource(StartPage(options.page))
        .insert_resource(TourRunning(options.tour))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Babylon interface gallery".into(),
                resolution: (1366, 768).into(),
                resizable: false,
                ..Window::default()
            }),
            ..WindowPlugin::default()
        }))
        .add_plugins((InterfaceThemePlugin::default(), KitPlugin, GalleryPlugin))
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                handle_input,
                switch_page.run_if(|tour: Res<TourRunning>| !tour.0),
            )
                .before(InterfaceSystems::Follow),
        );
    if options.tour {
        app.add_plugins(TourPlugin { page: options.page });
    }
    app
}
