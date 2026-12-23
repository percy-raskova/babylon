//! The player's decision-model settings (settings menu, PER-414) and the
//! lane's status report back to that menu.
//!
//! File: `$XDG_CONFIG_HOME/babylon/settings.toml` (else `~/.config/...`),
//! section `[decision_model]`: `enabled = true|false` (default true),
//! `device = "cpu"|"gpu"` (default gpu, falling back to the CPU). `BABYLON_DECISION_DEVICE` overrides
//! the device. The client writes the file; this crate only reads it. A
//! setting is read between periods, when the host asks; what it decided is
//! recorded per period, so no replay depends on it.

use std::env;
use std::fs;
use std::io::{Error as IoError, Result as IoResult};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

/// Where the model runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DecisionDevice {
    Cpu,
    Gpu,
}

impl DecisionDevice {
    fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "cpu" => Some(Self::Cpu),
            "gpu" => Some(Self::Gpu),
            _ => None,
        }
    }
}

/// The settings as read, with any value that was ignored and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionSettings {
    pub enabled: bool,
    pub device: DecisionDevice,
    /// Values present but unusable; each fell back to its default.
    pub ignored: Vec<String>,
}

impl Default for DecisionSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            device: DecisionDevice::Gpu,
            ignored: Vec::new(),
        }
    }
}

fn home_dir(xdg: &str, fallback: &str) -> Option<PathBuf> {
    match env::var_os(xdg) {
        Some(dir) if !dir.is_empty() => Some(PathBuf::from(dir)),
        _ => env::var_os("HOME").map(|home| PathBuf::from(home).join(fallback)),
    }
}

/// The settings file's path, when a home is known.
#[must_use]
pub fn settings_path() -> Option<PathBuf> {
    home_dir("XDG_CONFIG_HOME", ".config").map(|dir| dir.join("babylon").join("settings.toml"))
}

impl DecisionSettings {
    /// Read the player's settings: env over file over defaults. A missing or
    /// unreadable file gives the defaults.
    #[must_use]
    pub fn load() -> Self {
        let text = settings_path().and_then(|path| fs::read_to_string(path).ok());
        let env_device = env::var("BABYLON_DECISION_DEVICE").ok();
        Self::resolve(text.as_deref(), env_device.as_deref())
    }

    /// The pure resolution behind [`Self::load`].
    #[must_use]
    pub fn resolve(file: Option<&str>, env_device: Option<&str>) -> Self {
        let mut out = Self::default();
        if let Some(text) = file {
            match text.parse::<Table>() {
                Ok(table) => {
                    if let Some(section) = table.get("decision_model") {
                        out.read_section(section);
                    }
                }
                Err(error) => out
                    .ignored
                    .push(format!("settings.toml does not parse: {error}")),
            }
        }
        if let Some(value) = env_device {
            match DecisionDevice::parse(value) {
                Some(device) => out.device = device,
                None => out
                    .ignored
                    .push(format!("BABYLON_DECISION_DEVICE={value:?}")),
            }
        }
        out
    }

    fn read_section(&mut self, section: &Value) {
        let Some(section) = section.as_table() else {
            self.ignored
                .push("[decision_model] is not a table".to_owned());
            return;
        };
        match section.get("enabled") {
            None => {}
            Some(Value::Boolean(on)) => self.enabled = *on,
            Some(other) => self.ignored.push(format!("enabled = {other}")),
        }
        match section.get("device") {
            None => {}
            Some(value) => match value.as_str().and_then(DecisionDevice::parse) {
                Some(device) => self.device = device,
                None => self.ignored.push(format!("device = {value}")),
            },
        }
    }
}

/// What the lane is actually running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneRunning {
    Cpu,
    Gpu,
    /// No model: disabled, or it could not start. City PD uses its rotation.
    Off,
    /// The model's files are not on this computer. City PD uses its rotation.
    NotInstalled,
    /// The model took too long to answer here, so it is not asked again until the next launch or a
    /// change of its settings. City PD uses its rotation.
    TooSlow,
}

/// The lane's report for the settings row, written by the host each time it
/// starts, restarts or gives up on the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneStatus {
    pub requested: DecisionDevice,
    pub running: LaneRunning,
    /// Why `running` differs from what was asked, or what is running.
    pub detail: String,
    pub updated_unix: u64,
}

/// The log of every question asked and its answer, one JSON line each, for a player who wants
/// to see what the model weighed (`$XDG_STATE_HOME/babylon/decision-log.jsonl`).
#[must_use]
pub fn log_path() -> Option<PathBuf> {
    home_dir("XDG_STATE_HOME", ".local/state")
        .map(|dir| dir.join("babylon").join("decision-log.jsonl"))
}

/// The status file's path, when a home is known.
#[must_use]
pub fn status_path() -> Option<PathBuf> {
    home_dir("XDG_STATE_HOME", ".local/state")
        .map(|dir| dir.join("babylon").join("decision-lane-status.json"))
}

impl LaneStatus {
    /// A status stamped now.
    #[must_use]
    pub fn now(requested: DecisionDevice, running: LaneRunning, detail: String) -> Self {
        let updated_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Self {
            requested,
            running,
            detail,
            updated_unix,
        }
    }

    /// The last status the host wrote, if any.
    #[must_use]
    pub fn read() -> Option<Self> {
        Self::read_from(&status_path()?)
    }

    /// Read a status file.
    #[must_use]
    pub fn read_from(path: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(path).ok()?).ok()
    }

    /// Write the status atomically (temporary file, then rename).
    ///
    /// # Errors
    /// The I/O error that stopped the write.
    pub fn write_to(&self, path: &Path) -> IoResult<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(IoError::other)?;
        let temporary = path.with_extension("json.tmp");
        fs::write(&temporary, bytes)?;
        fs::rename(temporary, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_on_the_gpu() {
        assert_eq!(
            DecisionSettings::resolve(None, None),
            DecisionSettings::default()
        );
    }

    #[test]
    fn the_file_sets_and_the_env_overrides_the_device() {
        let file = "[audio]\nmusic = 0.3\n\n[decision_model]\nenabled = true\ndevice = \"gpu\"\n";
        let s = DecisionSettings::resolve(Some(file), None);
        assert!(s.enabled);
        assert_eq!(s.device, DecisionDevice::Gpu);
        let s = DecisionSettings::resolve(Some(file), Some("CPU"));
        assert_eq!(s.device, DecisionDevice::Cpu);
        assert_eq!(s.ignored, Vec::<String>::new());
    }

    #[test]
    fn unusable_values_fall_back_and_are_named() {
        let s = DecisionSettings::resolve(
            Some("[decision_model]\nenabled = \"yes\"\ndevice = \"tpu\"\n"),
            Some("npu"),
        );
        assert_eq!((s.enabled, s.device), (true, DecisionDevice::Gpu));
        assert_eq!(s.ignored.len(), 3);
        let broken = DecisionSettings::resolve(Some("[decision_model\n"), None);
        assert_eq!(broken.ignored.len(), 1);
    }

    #[test]
    fn a_status_round_trips_through_its_file() {
        let dir = env::temp_dir().join(format!("babylon-decision-status-{}", std::process::id()));
        let path = dir.join("decision-lane-status.json");
        let status = LaneStatus::now(
            DecisionDevice::Gpu,
            LaneRunning::Cpu,
            "no Vulkan device".to_owned(),
        );
        status.write_to(&path).expect("write status");
        assert_eq!(LaneStatus::read_from(&path), Some(status));
        fs::remove_dir_all(dir).expect("clean up");
    }
}
