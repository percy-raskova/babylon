//! The player's settings file: one TOML document of display, sound, decision-model and debug
//! preferences, kept between launches.
//!
//! The file is `$XDG_CONFIG_HOME/babylon/settings.toml`, else
//! `$HOME/.config/babylon/settings.toml`. It is presentation and preference only: no campaign
//! request, tick input, save or hash reads it. The engine reads its `[decision_model]` table
//! itself between periods.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use toml::de::Error as TomlError;
use toml::{Table, Value};

use super::disk;
use crate::navigation::GodMode;
use crate::observer_audio::ObserverAudioSettings;

/// The schema version the client reads and writes.
pub(crate) const SETTINGS_VERSION: i64 = 1;

/// The largest settings file the client reads.
const MAX_SETTINGS_BYTES: u64 = 64 * 1024;

/// The first lines of a written file.
const HEADER: &str =
    "# Babylon player settings. The game rewrites this file when a setting changes.\n";

/// The settings file under the XDG configuration directory, else under `$HOME/.config`.
///
/// # Errors
/// Refuses when no absolute base directory is set.
pub(crate) fn settings_path(
    config_home: Option<OsString>,
    home: Option<OsString>,
) -> Result<PathBuf, String> {
    Ok(disk::base_directory(config_home, home, ".config")?.join("settings.toml"))
}

/// [`settings_path`] from the process environment.
///
/// # Errors
/// As [`settings_path`].
pub(crate) fn settings_path_from_environment() -> Result<PathBuf, String> {
    settings_path(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    )
}

/// The interface size: the fitted scale, or that scale enlarged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum InterfaceSize {
    /// The scale fitted to the window.
    #[default]
    Automatic,
    /// The fitted scale enlarged by the shell's larger-interface factor.
    Larger,
}

/// Where the engine runs the decision model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ModelDevice {
    /// The processor.
    Cpu,
    /// The graphics card, when the engine finds one; else it falls back to the processor.
    #[default]
    Gpu,
}

/// A volume in whole percent, from 0 (muted) to 100.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub(crate) struct Percent(u8);

impl Percent {
    /// The percent of a volume in `0.0..=1.0`, rounded; a value outside the range is clamped.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the value is clamped to 0..=100 and rounded before the cast; NaN casts to 0"
    )]
    pub(crate) fn of_volume(volume: f32) -> Self {
        Self((volume.clamp(0.0, 1.0) * 100.0).round() as u8)
    }

    /// The volume in `0.0..=1.0`.
    #[must_use]
    pub(crate) fn volume(self) -> f32 {
        f32::from(self.0) / 100.0
    }

    /// The whole percent.
    #[must_use]
    pub(crate) const fn get(self) -> u8 {
        self.0
    }

    /// A percent that is already in range.
    #[must_use]
    pub(crate) const fn new_clamped(value: u8) -> Self {
        Self(if value > 100 { 100 } else { value })
    }
}

impl TryFrom<u8> for Percent {
    type Error = String;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        if value > 100 {
            return Err(format!("a volume runs from 0 to 100, got {value}"));
        }
        Ok(Self(value))
    }
}

impl From<Percent> for u8 {
    fn from(value: Percent) -> Self {
        value.0
    }
}

/// The `[display]` table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct DisplaySettings {
    /// The interface size.
    pub ui_scale: InterfaceSize,
    /// Whether the shell keeps its animations still.
    pub reduced_motion: bool,
}

/// The `[sound]` table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SoundSettings {
    /// The music volume.
    pub music_volume: Percent,
    /// The sound effects volume.
    pub effects_volume: Percent,
}

impl Default for SoundSettings {
    fn default() -> Self {
        let audio = ObserverAudioSettings::default();
        Self {
            music_volume: Percent::of_volume(audio.music_volume),
            effects_volume: Percent::of_volume(audio.effects_volume),
        }
    }
}

/// The `[decision_model]` table.
///
/// The keys are agreed with the decision-model lane (`babylon-decision`, draft PR #1237). The
/// engine reads this table itself between periods, so a change applies at the next period.
/// Unknown keys in the table are kept: the engine may add its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct DecisionModelSettings {
    /// Whether City PD's choice uses the decision model; off, it uses its rotation rule. On by
    /// default: where the model cannot start, City PD keeps its rotation and the menu says why.
    pub enabled: bool,
    /// Where the engine runs the model.
    pub device: ModelDevice,
}

impl Default for DecisionModelSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            device: ModelDevice::Gpu,
        }
    }
}

/// The `[debug]` table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct DebugSettings {
    /// The global debug setting, written as `true` or `false`.
    #[serde(with = "god_mode_flag")]
    pub god_mode: GodMode,
}

/// The settings the file holds. A table or key the file leaves out takes its default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PlayerSettings {
    /// The `[display]` table.
    pub display: DisplaySettings,
    /// The `[sound]` table.
    pub sound: SoundSettings,
    /// The `[decision_model]` table.
    pub decision_model: DecisionModelSettings,
    /// The `[debug]` table.
    pub debug: DebugSettings,
}

impl PlayerSettings {
    /// `self` with each field that differs between `before` and `after` taken from `after`.
    ///
    /// A launch flag can make the settings in play differ from the file's. Only the fields the
    /// player changed since `before` are written, so a flag never reaches the file.
    #[must_use]
    pub(crate) fn with_changes(self, before: Self, after: Self) -> Self {
        fn pick<T: PartialEq>(file: T, before: &T, after: T) -> T {
            if *before == after {
                file
            } else {
                after
            }
        }
        Self {
            display: DisplaySettings {
                ui_scale: pick(
                    self.display.ui_scale,
                    &before.display.ui_scale,
                    after.display.ui_scale,
                ),
                reduced_motion: pick(
                    self.display.reduced_motion,
                    &before.display.reduced_motion,
                    after.display.reduced_motion,
                ),
            },
            sound: SoundSettings {
                music_volume: pick(
                    self.sound.music_volume,
                    &before.sound.music_volume,
                    after.sound.music_volume,
                ),
                effects_volume: pick(
                    self.sound.effects_volume,
                    &before.sound.effects_volume,
                    after.sound.effects_volume,
                ),
            },
            decision_model: DecisionModelSettings {
                enabled: pick(
                    self.decision_model.enabled,
                    &before.decision_model.enabled,
                    after.decision_model.enabled,
                ),
                device: pick(
                    self.decision_model.device,
                    &before.decision_model.device,
                    after.decision_model.device,
                ),
            },
            debug: DebugSettings {
                god_mode: pick(
                    self.debug.god_mode,
                    &before.debug.god_mode,
                    after.debug.god_mode,
                ),
            },
        }
    }
}

/// A file that was read: its settings and the whole document, unknown keys included.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StoredSettings {
    /// The settings.
    pub settings: PlayerSettings,
    /// The parsed document. A write keeps every key the client does not know.
    pub document: Table,
}

/// The file's settings, or `None` when there is no file.
///
/// # Errors
/// Refuses an unreadable, oversized, non-UTF-8 or malformed file, a version other than
/// [`SETTINGS_VERSION`] and a value of the wrong kind or range, with a short reason.
pub(crate) fn read(path: &Path) -> Result<Option<StoredSettings>, String> {
    let Some(bytes) = disk::read_capped(path, MAX_SETTINGS_BYTES)? else {
        return Ok(None);
    };
    let text = String::from_utf8(bytes).map_err(|_| "the file is not UTF-8 text".to_owned())?;
    parse(&text).map(Some)
}

/// The settings a TOML document holds.
///
/// # Errors
/// As [`read`], for the text alone.
pub(crate) fn parse(text: &str) -> Result<StoredSettings, String> {
    let document: Table = text
        .parse()
        .map_err(|error: TomlError| format!("the file is not TOML: {}", error.message()))?;
    match document.get("version") {
        Some(Value::Integer(SETTINGS_VERSION)) => {}
        Some(Value::Integer(other)) => {
            return Err(format!("version {other} is not supported"));
        }
        Some(_) => return Err("the version is not a number".into()),
        None => return Err("the file has no version".into()),
    }
    let settings: PlayerSettings = document
        .clone()
        .try_into()
        .map_err(|error: TomlError| format!("a value is not valid: {}", error.message()))?;
    Ok(StoredSettings { settings, document })
}

/// The text of `settings` laid over `document`: the client's keys replace their values and
/// every other key and table is kept.
///
/// # Errors
/// Refuses when the settings cannot be encoded.
pub(crate) fn render(
    settings: PlayerSettings,
    document: &Table,
) -> Result<(String, Table), String> {
    let known =
        Table::try_from(settings).map_err(|_| "the settings cannot be encoded".to_owned())?;
    let mut merged = document.clone();
    merged.insert("version".into(), Value::Integer(SETTINGS_VERSION));
    for (name, value) in known {
        match (merged.get_mut(&name), value) {
            (Some(Value::Table(kept)), Value::Table(section)) => kept.extend(section),
            (_, value) => {
                merged.insert(name, value);
            }
        }
    }
    let body =
        toml::to_string_pretty(&merged).map_err(|_| "the settings cannot be encoded".to_owned())?;
    Ok((format!("{HEADER}{body}"), merged))
}

/// Writes `settings` over `document` to `path` atomically and returns the document written.
///
/// # Errors
/// Refuses when the settings cannot be encoded or the file cannot be written.
pub(crate) fn write(
    path: &Path,
    settings: PlayerSettings,
    document: &Table,
) -> Result<Table, String> {
    let (text, merged) = render(settings, document)?;
    disk::write_atomic(path, text.as_bytes())?;
    Ok(merged)
}

/// `GodMode` as the `true` or `false` of the file.
mod god_mode_flag {
    use super::{Deserialize, Deserializer, GodMode, Serializer};

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's `with` attribute hands the field over by reference"
    )]
    pub(super) fn serialize<S: Serializer>(
        value: &GodMode,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_bool(matches!(value, GodMode::On))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<GodMode, D::Error> {
        Ok(if bool::deserialize(deserializer)? {
            GodMode::On
        } else {
            GodMode::Off
        })
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::path::PathBuf;

    use toml::{Table, Value};
    use uuid::Uuid;

    use super::{DecisionModelSettings, InterfaceSize, ModelDevice, Percent, PlayerSettings};
    use crate::navigation::GodMode;
    use crate::test_support::EnvVarGuard;

    fn temporary_path() -> (PathBuf, PathBuf) {
        let directory = std::env::temp_dir().join(format!("babylon-settings-{}", Uuid::new_v4()));
        let path = directory.join("babylon").join("settings.toml");
        (directory, path)
    }

    fn changed() -> PlayerSettings {
        let mut settings = PlayerSettings::default();
        settings.display.ui_scale = InterfaceSize::Larger;
        settings.display.reduced_motion = true;
        settings.sound.music_volume = Percent::new_clamped(75);
        settings.sound.effects_volume = Percent::new_clamped(0);
        settings.decision_model = DecisionModelSettings {
            enabled: true,
            device: ModelDevice::Gpu,
        };
        settings.debug.god_mode = GodMode::Off;
        settings
    }

    #[test]
    fn the_defaults_are_the_shells_defaults() {
        let settings = PlayerSettings::default();
        assert_eq!(settings.display.ui_scale, InterfaceSize::Automatic);
        assert!(!settings.display.reduced_motion);
        assert_eq!(settings.sound.music_volume.get(), 25);
        assert_eq!(settings.sound.effects_volume.get(), 40);
        assert!(settings.decision_model.enabled, "the model starts on");
        assert_eq!(settings.decision_model.device, ModelDevice::Gpu);
        assert_eq!(settings.debug.god_mode, GodMode::default());
    }

    #[test]
    fn a_written_file_reads_back_the_same_settings() {
        let (directory, path) = temporary_path();
        assert_eq!(
            super::read(&path),
            Ok(None),
            "a missing file is no settings"
        );
        let settings = changed();
        super::write(&path, settings, &Table::new()).expect("the fixture directory is writable");
        let stored = super::read(&path)
            .expect("the written file reads")
            .expect("the written file exists");
        assert_eq!(stored.settings, settings);
        let text = fs::read_to_string(&path).expect("the written file is text");
        for line in [
            "version = 1",
            "[display]",
            "ui_scale = \"larger\"",
            "reduced_motion = true",
            "[sound]",
            "music_volume = 75",
            "effects_volume = 0",
            "[decision_model]",
            "enabled = true",
            "device = \"gpu\"",
            "[debug]",
            "god_mode = false",
        ] {
            assert!(
                text.lines().any(|found| found == line),
                "the file names {line:?} in readable words:\n{text}"
            );
        }
        fs::remove_dir_all(directory).expect("the fixture directory exists before removal");
    }

    #[test]
    fn a_partial_file_takes_the_default_for_each_key_it_leaves_out() {
        let stored = super::parse("version = 1\n[decision_model]\nenabled = false\n")
            .expect("a partial file is valid");
        let mut expected = PlayerSettings::default();
        expected.decision_model.enabled = false;
        assert_eq!(stored.settings, expected);
    }

    #[test]
    fn unknown_keys_are_tolerated_and_kept_when_the_client_writes() {
        let stored = super::parse(
            "version = 1\nfuture = \"kept\"\n[decision_model]\ndevice = \"gpu\"\nmodel = \"pinned-7\"\n[engine]\nthreads = 4\n",
        )
        .expect("unknown keys are tolerated");
        assert_eq!(stored.settings.decision_model.device, ModelDevice::Gpu);
        let mut settings = stored.settings;
        settings.decision_model.enabled = true;
        let (text, merged) =
            super::render(settings, &stored.document).expect("the settings encode");
        let again = super::parse(&text).expect("the rendered file is valid");
        assert_eq!(again.settings, settings);
        assert_eq!(merged.get("future"), Some(&Value::String("kept".into())));
        let model = merged
            .get("decision_model")
            .and_then(Value::as_table)
            .expect("the decision model table stays a table");
        assert_eq!(model.get("model"), Some(&Value::String("pinned-7".into())));
        assert_eq!(model.get("enabled"), Some(&Value::Boolean(true)));
        assert!(
            text.contains("[engine]"),
            "an unknown table is kept:\n{text}"
        );
    }

    #[test]
    fn an_invalid_file_is_refused_with_a_reason() {
        for (text, reason) in [
            ("version = 1\n[display\n", "not TOML"),
            ("[display]\nreduced_motion = true\n", "no version"),
            ("version = 2\n", "version 2"),
            ("version = \"1\"\n", "not a number"),
            ("version = 1\n[sound]\nmusic_volume = 101\n", "not valid"),
            ("version = 1\n[sound]\nmusic_volume = -1\n", "not valid"),
            ("version = 1\n[display]\nui_scale = 1.25\n", "not valid"),
            (
                "version = 1\n[decision_model]\ndevice = \"tpu\"\n",
                "not valid",
            ),
            ("version = 1\n[debug]\ngod_mode = \"on\"\n", "not valid"),
        ] {
            let refusal = super::parse(text).expect_err("the file is invalid");
            assert!(refusal.contains(reason), "{text:?} gave {refusal:?}");
        }
    }

    #[test]
    fn an_oversized_or_binary_file_is_refused() {
        let (directory, path) = temporary_path();
        fs::create_dir_all(path.parent().expect("the path has a directory"))
            .expect("the fixture directory is writable");
        fs::write(&path, vec![b'#'; 70 * 1024]).expect("the fixture file is writable");
        assert!(
            super::read(&path).is_err(),
            "a file over the cap is refused"
        );
        fs::write(&path, [0xff, 0xfe]).expect("the fixture file is writable");
        assert!(
            super::read(&path).is_err(),
            "a file that is not UTF-8 is refused"
        );
        fs::remove_dir_all(directory).expect("the fixture directory exists before removal");
    }

    #[test]
    fn only_the_fields_the_player_changed_reach_the_file() {
        let file = PlayerSettings::default();
        let mut launched = file;
        launched.debug.god_mode = GodMode::Off;
        let mut after = launched;
        after.sound.music_volume = Percent::new_clamped(100);
        let written = file.with_changes(launched, after);
        assert_eq!(written.sound.music_volume, Percent::new_clamped(100));
        assert_eq!(
            written.debug.god_mode, file.debug.god_mode,
            "the launch flag stays out of the file"
        );
        let mut flipped = after;
        flipped.debug.god_mode = GodMode::On;
        assert_eq!(
            file.with_changes(after, flipped).debug.god_mode,
            GodMode::On
        );
    }

    #[test]
    fn the_settings_path_follows_xdg_then_home() {
        let os = |value: &str| Some(OsString::from(value));
        assert_eq!(
            super::settings_path(os("/config"), os("/home/player")),
            Ok(PathBuf::from("/config/babylon/settings.toml"))
        );
        assert_eq!(
            super::settings_path(None, os("/home/player")),
            Ok(PathBuf::from("/home/player/.config/babylon/settings.toml"))
        );
        assert!(super::settings_path(os("config"), os("/home/player")).is_err());
        let environment = EnvVarGuard::lock("XDG_CONFIG_HOME");
        environment.set("/tmp/babylon-xdg-config");
        assert_eq!(
            super::settings_path_from_environment(),
            Ok(PathBuf::from(
                "/tmp/babylon-xdg-config/babylon/settings.toml"
            ))
        );
        environment.set("relative");
        assert!(super::settings_path_from_environment().is_err());
    }

    #[test]
    fn a_volume_converts_to_whole_percent_and_back() {
        assert_eq!(Percent::of_volume(0.25).get(), 25);
        assert_eq!(Percent::of_volume(0.4).get(), 40);
        assert_eq!(Percent::of_volume(1.5).get(), 100);
        assert_eq!(Percent::of_volume(-1.0).get(), 0);
        assert!((Percent::new_clamped(75).volume() - 0.75).abs() < f32::EPSILON);
    }
}
