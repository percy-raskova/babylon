//! The settings in play: what the file holds, what the launch made of it, and what the page
//! says about the file.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use toml::Table;

use super::file::{
    self, DebugSettings, DecisionModelSettings, DisplaySettings, InterfaceSize, Percent,
    PlayerSettings, SoundSettings,
};
use super::lane_status;
use crate::navigation::GodMode;
use crate::observer_audio::ObserverAudioSettings;
use crate::observer_ui::ObserverUiState;

/// The player's settings file and the settings in play.
///
/// The display, sound and debug settings in play live in the shell's own resources. The
/// decision-model settings live here: only the settings page and the engine use them.
#[derive(Resource, Debug)]
pub(crate) struct SettingsStore {
    /// The settings file; `None` when the run keeps no file.
    path: Option<PathBuf>,
    /// The decision-model lane's status file; `None` when no state directory is known.
    lane_status: Option<PathBuf>,
    /// What the file holds, or the defaults when there is no valid file.
    file: PlayerSettings,
    /// The file's document, unknown keys included; empty when there is no valid file.
    document: Table,
    /// The settings in play when last compared: the launch's, then each change.
    in_play: PlayerSettings,
    /// The decision-model settings in play.
    decision_model: DecisionModelSettings,
    /// One line about the file for the settings page: a file that was not used, or a write
    /// that failed.
    notice: Option<String>,
}

impl Default for SettingsStore {
    /// A store that keeps no file: the defaults, and nothing written.
    fn default() -> Self {
        Self::detached()
    }
}

impl SettingsStore {
    /// A store that keeps no file, for a run that must not read or write the player's own
    /// settings, such as the qualification harness.
    #[must_use]
    pub(crate) fn detached() -> Self {
        Self::with_file(None, None, None, PlayerSettings::default(), Table::new())
    }

    /// The store of the settings file and the lane status file the environment names.
    #[must_use]
    pub(crate) fn from_environment() -> Self {
        Self::open(
            file::settings_path_from_environment(),
            lane_status::status_path_from_environment().ok(),
        )
    }

    /// The store of the settings file at `path`. A missing file is the defaults. An invalid
    /// file is the defaults with a notice, and it stays on disk until a setting changes.
    #[must_use]
    pub(crate) fn open(path: Result<PathBuf, String>, lane_status: Option<PathBuf>) -> Self {
        let path = match path {
            Ok(path) => path,
            Err(reason) => {
                warn!("Player settings are not kept: {reason}");
                return Self::with_file(
                    None,
                    lane_status,
                    Some(format!("Settings are not saved: {reason}")),
                    PlayerSettings::default(),
                    Table::new(),
                );
            }
        };
        match file::read(&path) {
            Ok(None) => Self::with_file(
                Some(path),
                lane_status,
                None,
                PlayerSettings::default(),
                Table::new(),
            ),
            Ok(Some(stored)) => Self::with_file(
                Some(path),
                lane_status,
                None,
                stored.settings,
                stored.document,
            ),
            Err(reason) => {
                warn!(
                    "The settings file {} was not used: {reason}",
                    path.display()
                );
                Self::with_file(
                    Some(path),
                    lane_status,
                    Some(format!(
                        "Settings file not used ({reason}); defaults apply until a setting changes."
                    )),
                    PlayerSettings::default(),
                    Table::new(),
                )
            }
        }
    }

    fn with_file(
        path: Option<PathBuf>,
        lane_status: Option<PathBuf>,
        notice: Option<String>,
        file: PlayerSettings,
        document: Table,
    ) -> Self {
        Self {
            path,
            lane_status,
            file,
            document,
            in_play: file,
            decision_model: file.decision_model,
            notice,
        }
    }

    /// The god mode of the launch: the flag or environment when either named one, else the
    /// file's. The launch's value is in play, and it reaches the file only if the player
    /// changes god mode.
    pub(crate) fn launch_god_mode(&mut self, flag: Option<GodMode>) -> GodMode {
        let god_mode = flag.unwrap_or(self.file.debug.god_mode);
        self.in_play.debug.god_mode = god_mode;
        god_mode
    }

    /// What the file holds, or the defaults.
    #[must_use]
    pub(crate) const fn file(&self) -> &PlayerSettings {
        &self.file
    }

    /// The decision-model settings in play.
    #[must_use]
    pub(crate) const fn decision_model(&self) -> DecisionModelSettings {
        self.decision_model
    }

    /// Changes the decision-model settings in play. The next comparison writes them.
    pub(crate) fn set_decision_model(&mut self, model: DecisionModelSettings) {
        self.decision_model = model;
    }

    /// The line about the file for the settings page, if there is one.
    #[must_use]
    pub(crate) fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// The decision-model lane's status file, if a state directory is known.
    #[must_use]
    pub(crate) fn lane_status_path(&self) -> Option<&Path> {
        self.lane_status.as_deref()
    }

    /// Whether `now` is the settings in play at the last comparison.
    #[must_use]
    pub(crate) fn records(&self, now: PlayerSettings) -> bool {
        now == self.in_play
    }

    /// Compares the settings in play with the last comparison, and writes the fields that
    /// changed. A write that fails leaves a notice and never stops play; the next change
    /// tries again.
    pub(crate) fn record(&mut self, now: PlayerSettings) {
        if now == self.in_play {
            return;
        }
        let next = self.file.with_changes(self.in_play, now);
        self.in_play = now;
        let Some(path) = self.path.as_deref() else {
            return;
        };
        match file::write(path, next, &self.document) {
            Ok(document) => {
                self.file = next;
                self.document = document;
                self.notice = None;
            }
            Err(reason) => {
                warn!(
                    "The settings file {} was not written: {reason}",
                    path.display()
                );
                self.notice = Some(format!("Settings not saved: {reason}. Play continues."));
            }
        }
    }
}

/// The settings in play, from the shell's resources and the store.
#[must_use]
pub(crate) fn in_play(
    ui: &ObserverUiState,
    audio: &ObserverAudioSettings,
    god_mode: GodMode,
    decision_model: DecisionModelSettings,
) -> PlayerSettings {
    PlayerSettings {
        display: DisplaySettings {
            ui_scale: if ui.larger_interface {
                InterfaceSize::Larger
            } else {
                InterfaceSize::Automatic
            },
            reduced_motion: ui.reduced_motion,
        },
        sound: SoundSettings {
            music_volume: Percent::of_volume(audio.music_volume),
            effects_volume: Percent::of_volume(audio.effects_volume),
        },
        decision_model,
        debug: DebugSettings { god_mode },
    }
}

/// Puts the display and sound settings into the shell's resources. A field that already holds
/// the value is not written, so change detection sees only real changes.
pub(crate) fn apply_display_and_sound(
    settings: PlayerSettings,
    ui: &mut ObserverUiState,
    audio: &mut ObserverAudioSettings,
) {
    let larger = settings.display.ui_scale == InterfaceSize::Larger;
    if ui.larger_interface != larger {
        ui.larger_interface = larger;
    }
    if ui.reduced_motion != settings.display.reduced_motion {
        ui.reduced_motion = settings.display.reduced_motion;
    }
    if Percent::of_volume(audio.music_volume) != settings.sound.music_volume {
        audio.music_volume = settings.sound.music_volume.volume();
    }
    if Percent::of_volume(audio.effects_volume) != settings.sound.effects_volume {
        audio.effects_volume = settings.sound.effects_volume.volume();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use toml::Table;
    use uuid::Uuid;

    use super::SettingsStore;
    use crate::navigation::GodMode;
    use crate::observer_audio::ObserverAudioSettings;
    use crate::observer_ui::ObserverUiState;
    use crate::settings::file::{self, Percent, PlayerSettings};

    fn temporary() -> (PathBuf, PathBuf) {
        let directory = std::env::temp_dir().join(format!("babylon-store-{}", Uuid::new_v4()));
        let path = directory.join("babylon").join("settings.toml");
        (directory, path)
    }

    #[test]
    fn the_flag_outranks_the_file_and_the_file_outranks_the_default() {
        let (directory, path) = temporary();
        let mut defaulted = SettingsStore::open(Ok(path.clone()), None);
        assert_eq!(
            defaulted.launch_god_mode(None),
            GodMode::default(),
            "no flag and no file: the default"
        );
        let mut settings = PlayerSettings::default();
        settings.debug.god_mode = GodMode::Off;
        file::write(&path, settings, &Table::new()).expect("the fixture is writable");
        let mut from_file = SettingsStore::open(Ok(path.clone()), None);
        assert_eq!(
            from_file.launch_god_mode(None),
            GodMode::Off,
            "the file outranks the default"
        );
        let mut flagged = SettingsStore::open(Ok(path.clone()), None);
        assert_eq!(
            flagged.launch_god_mode(Some(GodMode::On)),
            GodMode::On,
            "the flag outranks the file"
        );
        // The flag stays out of the file when the player changes something else.
        let mut now = *flagged.file();
        now.debug.god_mode = GodMode::On;
        now.sound.music_volume = Percent::new_clamped(100);
        flagged.record(now);
        let written = file::read(&path)
            .expect("the file reads")
            .expect("the file exists");
        assert_eq!(
            written.settings.sound.music_volume,
            Percent::new_clamped(100)
        );
        assert_eq!(written.settings.debug.god_mode, GodMode::Off);
        fs::remove_dir_all(directory).expect("the fixture directory exists before removal");
    }

    #[test]
    fn an_invalid_file_is_the_defaults_with_a_notice_and_is_kept_until_a_change() {
        let (directory, path) = temporary();
        fs::create_dir_all(path.parent().expect("the path has a directory"))
            .expect("the fixture is writable");
        fs::write(&path, "version = 1\n[sound\n").expect("the fixture is writable");
        let mut store = SettingsStore::open(Ok(path.clone()), None);
        assert_eq!(*store.file(), PlayerSettings::default());
        let notice = store.notice().expect("an invalid file leaves a notice");
        assert!(notice.contains("not used"), "{notice}");
        assert!(!notice.contains('\n'), "the notice is one line: {notice}");
        let god_mode = store.launch_god_mode(None);
        store.record(super::in_play(
            &ObserverUiState::default(),
            &ObserverAudioSettings::default(),
            god_mode,
            store.decision_model(),
        ));
        assert_eq!(
            fs::read_to_string(&path).expect("the file is text"),
            "version = 1\n[sound\n",
            "nothing changed, so the file is left as it is"
        );
        let mut now = PlayerSettings::default();
        now.display.reduced_motion = true;
        store.record(now);
        assert!(store.notice().is_none(), "a good write clears the notice");
        let written = file::read(&path)
            .expect("the file reads")
            .expect("it exists");
        assert!(written.settings.display.reduced_motion);
        fs::remove_dir_all(directory).expect("the fixture directory exists before removal");
    }

    #[test]
    fn a_failed_write_leaves_a_one_line_notice_and_play_continues() {
        let (directory, path) = temporary();
        // A file where the directory must be makes every write fail.
        fs::create_dir_all(&directory).expect("the fixture is writable");
        fs::write(directory.join("babylon"), "not a directory").expect("the fixture is writable");
        let mut store = SettingsStore::open(Ok(path), None);
        let mut now = PlayerSettings::default();
        now.sound.effects_volume = Percent::new_clamped(100);
        store.record(now);
        let notice = store.notice().expect("a failed write leaves a notice");
        assert!(notice.starts_with("Settings not saved"), "{notice}");
        assert!(!notice.contains('\n'), "{notice}");
        fs::remove_dir_all(directory).expect("the fixture directory exists before removal");
    }

    #[test]
    fn a_detached_store_never_writes() {
        let mut store = SettingsStore::detached();
        let mut now = PlayerSettings::default();
        now.display.reduced_motion = true;
        store.record(now);
        assert!(store.notice().is_none());
        assert_eq!(*store.file(), PlayerSettings::default());
    }

    #[test]
    fn a_missing_home_keeps_no_file_and_says_so() {
        let store = SettingsStore::open(Err("No home directory is set.".into()), None);
        let notice = store
            .notice()
            .expect("the page says settings are not saved");
        assert!(notice.contains("not saved"), "{notice}");
    }
}
