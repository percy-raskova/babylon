//! Opens the interface gallery in a window, with no database.
//!
//! `--theme observer` starts in the observer theme and `--exit-after <seconds>`
//! quits by itself. `T` switches the theme and `Escape` quits.

use std::process;

use bevy::app::AppExit;
use bevy::prelude::{
    App, ButtonInput, Camera2d, Commands, DefaultPlugins, KeyCode, MessageWriter, PluginGroup, Res,
    ResMut, Resource, Startup, Time, Update, Window, WindowPlugin,
};

use babylon_interface::gallery::{self, GalleryPlugin};
use babylon_interface::kit::KitPlugin;
use babylon_interface::theme::{InterfaceFonts, InterfaceThemePlugin, Theme, ThemeId};

/// The command line of the example.
struct Options {
    /// The theme to start in.
    theme: Theme,
    /// Seconds after which the example quits by itself.
    exit_after: Option<f32>,
}

/// Seconds after which the example quits, when the command line gave one.
#[derive(Resource)]
struct ExitAfter(Option<f32>);

/// Reads the command line, or names what was wrong with it.
fn parse_options(arguments: &[String]) -> Result<Options, String> {
    let mut options = Options {
        theme: Theme::play(),
        exit_after: None,
    };
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        match (argument.as_str(), rest.next().map(String::as_str)) {
            ("--theme", Some("observer")) => options.theme = Theme::observer(),
            ("--theme", Some("play")) => options.theme = Theme::play(),
            ("--exit-after", Some(seconds)) => {
                let parsed = seconds
                    .parse::<f32>()
                    .map_err(|error| format!("--exit-after {seconds}: {error}"))?;
                options.exit_after = Some(parsed);
            }
            _ => return Err(format!("unknown argument {argument}")),
        }
    }
    Ok(options)
}

/// Adds the camera and the gallery page.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
fn setup(mut commands: Commands, theme: Res<Theme>, fonts: Res<InterfaceFonts>) {
    commands.spawn(Camera2d);
    gallery::spawn(&mut commands, &theme, &fonts);
}

/// `T` switches the theme; `Escape` quits; the timer, when set, quits.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
fn handle_input(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    exit_after: Res<ExitAfter>,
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
    if keys.just_pressed(KeyCode::Escape) || timed_out {
        exits.write(AppExit::Success);
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let options = match parse_options(&arguments) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            eprintln!("usage: gallery [--theme play|observer] [--exit-after <seconds>]");
            process::exit(2);
        }
    };
    App::new()
        .insert_resource(options.theme)
        .insert_resource(ExitAfter(options.exit_after))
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
        .add_systems(Update, handle_input)
        .run();
}
