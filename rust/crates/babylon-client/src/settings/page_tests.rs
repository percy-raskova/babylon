//! The settings page in a Bevy app: its sections and rows, the presses and keys that change a
//! setting, the file each change writes, and the lane status line.

use std::fs;
use std::path::{Path, PathBuf};

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use toml::Table;
use uuid::Uuid;

use super::file::{self, InterfaceSize, ModelDevice, Percent, PlayerSettings};
use super::page::{
    self, LanePoll, SettingControl, SettingKey, SettingsNotice, SettingsPageSlot, SECTIONS,
};
use super::{SettingsPlugin, SettingsStore};
use crate::decision_surface::DeclaredSurface;
use crate::game_dice::NextDice;
use crate::kit_surface::support as kit_support;
use crate::navigation::support;
use crate::navigation::{GodMode, Launch, NavigationSnapshot, Perspective, TitleMenu};
use crate::observer::ObserverSession;
use crate::observer_audio::ObserverAudioSettings;
use crate::observer_focus::ObserverFocusPlugin;
use crate::observer_ui::{ObserverCommand, ObserverUiState};
use crate::test_support::HeadlessVisibilityPlugin;

/// A disposable directory with the settings file and the lane status file in it.
struct Files {
    directory: PathBuf,
    settings: PathBuf,
    status: PathBuf,
}

impl Files {
    fn new() -> Self {
        let directory = std::env::temp_dir().join(format!("babylon-page-{}", Uuid::new_v4()));
        Self {
            settings: directory
                .join("config")
                .join("babylon")
                .join("settings.toml"),
            status: directory
                .join("state")
                .join("babylon")
                .join("decision-lane-status.json"),
            directory,
        }
    }

    fn store(&self) -> SettingsStore {
        SettingsStore::open(Ok(self.settings.clone()), Some(self.status.clone()))
    }

    fn written(&self) -> PlayerSettings {
        file::read(&self.settings)
            .expect("the settings file reads")
            .expect("a change wrote the settings file")
            .settings
    }

    fn write_status(&self, json: &str) {
        let parent = self
            .status
            .parent()
            .expect("the status file has a directory");
        fs::create_dir_all(parent).expect("the fixture directory is writable");
        fs::write(&self.status, json).expect("the fixture file is writable");
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

/// The kit app with the settings plugin, the shell's resources, a window and one page slot,
/// at `at`.
fn page_app(store: SettingsStore, at: NavigationSnapshot) -> App {
    let mut app = kit_support::kit_app();
    app.add_plugins((ObserverFocusPlugin, HeadlessVisibilityPlugin))
        .insert_resource(support::continuable_session())
        .init_resource::<ObserverUiState>()
        .init_resource::<ObserverAudioSettings>()
        .add_message::<ObserverCommand>()
        .insert_resource(store)
        .add_plugins(SettingsPlugin)
        // Select the fixture's lane independently of the host's launch preferences.
        .insert_resource(LanePoll::for_launch(true));
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    let root = app
        .world_mut()
        .spawn((Node::default(), TabGroup::new(0)))
        .id();
    app.world_mut().spawn((page::page_slot(), ChildOf(root)));
    support::put_at(&mut app, at);
    app.update();
    app.update();
    app
}

fn title_settings() -> NavigationSnapshot {
    NavigationSnapshot::title(TitleMenu::Settings, Launch::Idle)
}

/// The texts of the page in order, depth first.
fn page_lines(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let slot = world
        .query_filtered::<Entity, With<SettingsPageSlot>>()
        .single(world)
        .expect("the app has one page");
    let mut lines = Vec::new();
    collect_texts(world, slot, &mut lines);
    lines
}

fn collect_texts(world: &World, entity: Entity, lines: &mut Vec<String>) {
    let Some(children) = world.entity(entity).get::<Children>() else {
        return;
    };
    for child in children {
        if let Some(text) = world.entity(*child).get::<Text>() {
            if !text.0.is_empty() {
                lines.push(text.0.clone());
            }
        }
        collect_texts(world, *child, lines);
    }
}

fn row(app: &mut App, key: SettingKey) -> Entity {
    let world = app.world_mut();
    world
        .query::<(Entity, &SettingControl)>()
        .iter(world)
        .find_map(|(entity, control)| (control.0 == key).then_some(entity))
        .expect("the page has the row")
}

fn click(app: &mut App, key: SettingKey) {
    let entity = row(app, key);
    app.world_mut().trigger(crate::ui::primary_click(entity));
    app.update();
}

fn key(app: &mut App, key_code: KeyCode, logical_key: Key) {
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(app.world())
        .expect("the app has one window");
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: logical_key.clone(),
            state,
            text: None,
            repeat: false,
            window,
        });
        app.update();
    }
}

#[test]
fn the_page_lists_its_sections_and_rows_with_their_values_in_order() {
    let files = Files::new();
    let mut app = page_app(files.store(), title_settings());
    let lines = page_lines(&mut app);
    let track = app
        .world()
        .resource::<ObserverAudioSettings>()
        .track_title();
    let expected = [
        "DISPLAY",
        "Observer perspective [K]",
        Perspective::FullObserver.label(),
        "Interface size [U]",
        "Automatic",
        "Reduced motion [M]",
        "Off",
        "SOUND",
        "Music volume [B]",
        "25%",
        "Sound effects volume [F]",
        "40%",
        "Next in-game track [J]",
    ];
    assert_eq!(lines[..expected.len()], expected, "{lines:#?}");
    assert!(
        lines[expected.len()].starts_with(track),
        "the track row names the track: {lines:#?}"
    );
    let rest = [
        "DECISION MODEL",
        "City PD uses the decision model",
        "On",
        "Run the model on",
        "GPU",
        "Not started yet",
        #[cfg(feature = "local-narration")]
        "Local narration off. Change downloads in Babylon Setup.",
        "NEW GAME",
        "Dice number of the next new game",
        "Picked for you. Type a number to choose",
        "DEBUG",
        "God mode",
        "On",
        "Restore defaults",
    ];
    assert_eq!(lines[expected.len() + 1..], rest, "{lines:#?}");
    let sections: Vec<&str> = SECTIONS.iter().map(|(title, _)| *title).collect();
    assert_eq!(
        sections,
        ["Display", "Sound", "Decision model", "New game", "Debug"]
    );
    assert!(!files.settings.exists(), "opening the page writes nothing");
}

#[test]
fn every_text_of_the_page_declares_its_surface() {
    let files = Files::new();
    let mut app = page_app(files.store(), title_settings());
    let world = app.world_mut();
    let undeclared = world
        .query_filtered::<&Text, Without<DeclaredSurface>>()
        .iter(world)
        .count();
    assert_eq!(
        undeclared, 0,
        "each text of the page declares the shell surface"
    );
}

#[test]
fn a_click_steps_a_row_and_writes_the_file() {
    let files = Files::new();
    let mut app = page_app(files.store(), title_settings());
    click(&mut app, SettingKey::InterfaceSize);
    assert!(app.world().resource::<ObserverUiState>().larger_interface);
    assert_eq!(files.written().display.ui_scale, InterfaceSize::Larger);
    assert!(page_lines(&mut app).contains(&"Larger (115%)".to_owned()));
    click(&mut app, SettingKey::ReducedMotion);
    assert!(files.written().display.reduced_motion);
    click(&mut app, SettingKey::DecisionModel);
    click(&mut app, SettingKey::ModelDevice);
    let written = files.written();
    assert!(
        !written.decision_model.enabled,
        "the model starts on, so a click turns it off"
    );
    assert_eq!(written.decision_model.device, ModelDevice::Cpu);
    let text = fs::read_to_string(&files.settings).expect("the file is text");
    for line in ["[decision_model]", "enabled = false", "device = \"cpu\""] {
        assert!(text.lines().any(|found| found == line), "{line}:\n{text}");
    }
}

#[test]
fn digits_typed_on_the_dice_row_choose_the_next_games_dice_and_no_file_keeps_them() {
    let files = Files::new();
    let mut app = page_app(files.store(), title_settings());
    let digit = |app: &mut App, code, text: &str| key(app, code, Key::Character(text.into()));
    digit(&mut app, KeyCode::Digit7, "7");
    assert_eq!(
        *app.world().resource::<NextDice>(),
        NextDice::default(),
        "digits typed elsewhere choose nothing"
    );
    let dice = row(&mut app, SettingKey::NextDice);
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(dice, FocusCause::Navigated);
    for (code, text) in [
        (KeyCode::Digit4, "4"),
        (KeyCode::Digit8, "8"),
        (KeyCode::KeyX, "x"),
        (KeyCode::Digit2, "2"),
        (KeyCode::Digit9, "9"),
    ] {
        digit(&mut app, code, text);
    }
    key(&mut app, KeyCode::Backspace, Key::Backspace);
    assert!(page_lines(&mut app).contains(&"482".to_owned()));
    click(&mut app, SettingKey::NextDice);
    assert!(
        page_lines(&mut app).contains(&"482".to_owned()),
        "a press on the row changes nothing"
    );
    assert!(!files.settings.exists(), "the number is for one game");
    click(&mut app, SettingKey::RestoreDefaults);
    assert_eq!(*app.world().resource::<NextDice>(), NextDice::default());
}

#[test]
fn left_and_right_change_the_focused_row() {
    let files = Files::new();
    let mut app = page_app(files.store(), title_settings());
    let music = row(&mut app, SettingKey::MusicVolume);
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(music, FocusCause::Navigated);
    key(&mut app, KeyCode::ArrowRight, Key::ArrowRight);
    assert_eq!(files.written().sound.music_volume.get(), 50);
    key(&mut app, KeyCode::ArrowLeft, Key::ArrowLeft);
    key(&mut app, KeyCode::ArrowLeft, Key::ArrowLeft);
    key(&mut app, KeyCode::ArrowLeft, Key::ArrowLeft);
    assert_eq!(
        files.written().sound.music_volume.get(),
        0,
        "Left stops at muted"
    );
    assert!(page_lines(&mut app).contains(&"Muted".to_owned()));
    assert!(
        app.world()
            .resource::<ObserverAudioSettings>()
            .music_volume
            .abs()
            < f32::EPSILON
    );
}

#[test]
fn a_hotkey_change_writes_the_file_too() {
    let files = Files::new();
    let mut app = page_app(files.store(), title_settings());
    // The runtime applies the U key's command to the shell's resource; the page follows it.
    app.world_mut()
        .resource_mut::<ObserverUiState>()
        .larger_interface = true;
    app.update();
    assert_eq!(files.written().display.ui_scale, InterfaceSize::Larger);
}

#[test]
fn the_god_mode_row_applies_at_once_and_is_saved() {
    let files = Files::new();
    let mut app = page_app(files.store(), title_settings());
    click(&mut app, SettingKey::GodMode);
    assert_eq!(*app.world().resource::<GodMode>(), GodMode::Off);
    assert_eq!(files.written().debug.god_mode, GodMode::Off);
    let text = fs::read_to_string(&files.settings).expect("the file is text");
    assert!(text.contains("[debug]\ngod_mode = false"), "{text}");
}

#[test]
fn restore_defaults_puts_every_setting_back_and_writes_the_file() {
    let files = Files::new();
    let mut changed = PlayerSettings::default();
    changed.display.reduced_motion = true;
    changed.sound.music_volume = Percent::new_clamped(100);
    changed.decision_model.enabled = false;
    changed.debug.god_mode = GodMode::Off;
    file::write(&files.settings, changed, &Table::new()).expect("the fixture is writable");
    let mut store = files.store();
    let god_mode = store.launch_god_mode(None);
    let mut app = page_app(store, title_settings());
    app.insert_resource(god_mode);
    app.update();
    assert!(
        app.world().resource::<ObserverUiState>().reduced_motion,
        "the file applies at launch"
    );
    click(&mut app, SettingKey::RestoreDefaults);
    assert_eq!(files.written(), PlayerSettings::default());
    assert!(!app.world().resource::<ObserverUiState>().reduced_motion);
    assert_eq!(*app.world().resource::<GodMode>(), GodMode::On);
    let music = app.world().resource::<ObserverAudioSettings>().music_volume;
    assert!((music - 0.25).abs() < f32::EPSILON, "{music}");
}

#[test]
fn the_status_line_reads_the_lane_file_when_the_page_opens() {
    let files = Files::new();
    let mut off = PlayerSettings::default();
    off.decision_model.enabled = false;
    file::write(&files.settings, off, &Table::new()).expect("the fixture is writable");
    files.write_status(
        r#"{"requested":"gpu","running":"cpu","detail":"no GPU found","updated_unix":1}"#,
    );
    let mut app = page_app(files.store(), NavigationSnapshot::title_home());
    support::put_at(&mut app, title_settings());
    app.update();
    assert!(page_lines(&mut app).contains(&"Off; City PD uses its rotation rule".to_owned()));
    #[cfg(feature = "local-narration")]
    assert!(page_lines(&mut app)
        .iter()
        .any(|line| line.starts_with("Local narration off.")));
    click(&mut app, SettingKey::DecisionModel);
    assert!(
        page_lines(&mut app).contains(&"GPU unavailable, using CPU: no GPU found".to_owned()),
        "{:#?}",
        page_lines(&mut app)
    );
    // The file changes while the page is closed; opening the page again reads it.
    files.write_status(r#"{"requested":"gpu","running":"gpu","detail":"","updated_unix":2}"#);
    support::put_at(&mut app, NavigationSnapshot::title_home());
    app.update();
    support::put_at(&mut app, title_settings());
    app.update();
    assert!(page_lines(&mut app).contains(&"On GPU, only while City PD decides".to_owned()));
    fs::remove_file(&files.status).expect("the fixture file exists");
    support::put_at(&mut app, NavigationSnapshot::title_home());
    app.update();
    support::put_at(&mut app, title_settings());
    app.update();
    assert!(page_lines(&mut app).contains(&"Not started yet".to_owned()));
}

#[test]
fn the_status_line_ignores_a_previous_gpu_report_when_models_are_skipped() {
    let files = Files::new();
    let mut on = PlayerSettings::default();
    on.decision_model.enabled = true;
    file::write(&files.settings, on, &Table::new()).expect("writable settings");
    files.write_status(r#"{"requested":"gpu","running":"gpu","detail":"","updated_unix":2}"#);
    let mut app = page_app(files.store(), NavigationSnapshot::title_home());
    app.insert_resource(LanePoll::for_launch(false));
    support::put_at(&mut app, title_settings());
    app.update();
    let lines = page_lines(&mut app);
    assert!(lines
        .iter()
        .any(|line| line.starts_with("Off for this launch.")));
    assert!(!lines.iter().any(|line| line.starts_with("On GPU")));
}

#[test]
fn an_invalid_file_shows_a_one_line_warning_and_the_defaults() {
    let files = Files::new();
    fs::create_dir_all(files.settings.parent().expect("the file has a directory"))
        .expect("the fixture directory is writable");
    fs::write(&files.settings, "version = 7\n").expect("the fixture file is writable");
    let mut app = page_app(files.store(), title_settings());
    let world = app.world_mut();
    let (notice, node) = world
        .query_filtered::<(&Text, &Node), With<SettingsNotice>>()
        .single(world)
        .expect("the page has one notice");
    assert!(notice.0.contains("version 7"), "{}", notice.0);
    assert!(!notice.0.contains('\n'));
    assert_ne!(node.display, Display::None);
    assert_eq!(
        fs::read_to_string(&files.settings).expect("the file is text"),
        "version = 7\n",
        "the file is kept until a setting changes"
    );
    assert!(page_lines(&mut app).contains(&"25%".to_owned()));
}

#[test]
fn the_rows_do_nothing_off_the_settings_page() {
    let files = Files::new();
    let mut app = page_app(files.store(), NavigationSnapshot::title_home());
    click(&mut app, SettingKey::InterfaceSize);
    assert!(!app.world().resource::<ObserverUiState>().larger_interface);
    assert!(!files.settings.exists());
}

#[test]
fn the_perspective_row_asks_the_shell_to_switch_view() {
    let files = Files::new();
    let mut app = page_app(files.store(), NavigationSnapshot::game_settings());
    click(&mut app, SettingKey::Perspective);
    let commands: Vec<ObserverCommand> = app
        .world_mut()
        .resource_mut::<Messages<ObserverCommand>>()
        .drain()
        .collect();
    assert_eq!(commands, [ObserverCommand::Perspective]);
}

#[test]
fn turning_god_mode_off_returns_an_organizer_campaign_to_its_earned_knowledge() {
    let files = Files::new();
    let mut app = page_app(files.store(), NavigationSnapshot::game_settings());
    let mut session: ObserverSession = support::continuable_session();
    session.organizer_enabled = true;
    session.set_perspective(Perspective::FullObserver);
    app.insert_resource(session);
    app.update();
    click(&mut app, SettingKey::GodMode);
    app.update();
    assert_eq!(
        app.world()
            .resource::<ObserverSession>()
            .context()
            .perspective,
        Perspective::PlayerKnowledge
    );
}

#[test]
fn the_store_path_is_never_the_real_home_in_these_tests() {
    let files = Files::new();
    assert!(files.settings.starts_with(std::env::temp_dir()));
    assert!(Path::new(&files.status).starts_with(std::env::temp_dir()));
}
