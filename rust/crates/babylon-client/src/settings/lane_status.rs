//! The decision-model lane's status file, and the one line the settings page shows from it.
//!
//! The engine writes `$XDG_STATE_HOME/babylon/decision-lane-status.json`, else
//! `$HOME/.local/state/babylon/decision-lane-status.json`, as JSON:
//! `{ "requested": "cpu"|"gpu", "running":
//! "cpu"|"gpu"|"off"|"not_installed"|"too_slow", "detail": "<text>",
//! "updated_unix": n }`. The client only reads it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::disk;
use super::file::{DecisionModelSettings, ModelDevice};

/// The largest status file the client reads.
const MAX_STATUS_BYTES: u64 = 16 * 1024;

/// The most characters of the engine's detail the page shows.
const MAX_DETAIL_CHARS: usize = 160;

/// The status file under the XDG state directory, else under `$HOME/.local/state`.
///
/// # Errors
/// Refuses when no absolute base directory is set.
pub(crate) fn status_path(
    state_home: Option<OsString>,
    home: Option<OsString>,
) -> Result<PathBuf, String> {
    Ok(disk::base_directory(state_home, home, ".local/state")?.join("decision-lane-status.json"))
}

/// [`status_path`] from the process environment.
///
/// # Errors
/// As [`status_path`].
pub(crate) fn status_path_from_environment() -> Result<PathBuf, String> {
    status_path(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
}

/// Where the engine runs the model now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Running {
    /// On the processor.
    Cpu,
    /// On the graphics card.
    Gpu,
    /// Not at all.
    Off,
    /// Not at all: its files are not on this computer.
    NotInstalled,
    /// Not at all: it took too long to answer on this computer.
    TooSlow,
}

/// What the status file says. Keys the client does not show, such as `updated_unix`, are
/// ignored, as are keys the engine may add.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct LaneStatus {
    /// The device the engine was asked for.
    pub requested: ModelDevice,
    /// Where the engine runs the model.
    pub running: Running,
    /// The engine's words about the run.
    #[serde(default)]
    pub detail: String,
}

/// One read of the status file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum LaneReading {
    /// The file has not been read.
    #[default]
    Unread,
    /// This launch excluded City PD, even if there is a report from an earlier session.
    Disabled,
    /// There is no file: the engine has not started the lane.
    Missing,
    /// The file could not be read or understood, with the reason.
    Unreadable(String),
    /// The file's status.
    Status(LaneStatus),
}

/// Reads the status file at `path`.
#[must_use]
pub(crate) fn read(path: &Path) -> LaneReading {
    match disk::read_capped(path, MAX_STATUS_BYTES) {
        Ok(None) => LaneReading::Missing,
        Ok(Some(bytes)) => match serde_json::from_slice::<LaneStatus>(&bytes) {
            Ok(status) => LaneReading::Status(status),
            Err(_) => LaneReading::Unreadable("the status file is not valid".into()),
        },
        Err(reason) => LaneReading::Unreadable(reason),
    }
}

/// The status line of the settings page, from the player's settings and the last read.
#[must_use]
pub(crate) fn status_line(model: DecisionModelSettings, reading: &LaneReading) -> String {
    if !model.enabled {
        return "Off; City PD uses its rotation rule".into();
    }
    match reading {
        LaneReading::Disabled => {
            "Off for this launch. Check Babylon Setup. City PD uses its rotation rule.".into()
        }
        LaneReading::Unread | LaneReading::Missing => "Not started yet".into(),
        LaneReading::Unreadable(reason) => format!("Model status unknown: {reason}"),
        LaneReading::Status(status) => match (status.requested, status.running) {
            (_, Running::NotInstalled) => {
                "Not installed; the next launch fetches it. City PD uses its rotation rule".into()
            }
            (_, Running::TooSlow) => {
                "Too slow on this computer; City PD uses its rotation rule".into()
            }
            (_, Running::Off) => "Model not running; City PD uses its rotation rule".into(),
            (ModelDevice::Gpu, Running::Cpu) => format!(
                "GPU unavailable, using CPU: {}",
                shortened(status.detail.trim())
            ),
            (_, Running::Gpu) => "On GPU, only while City PD decides".into(),
            (ModelDevice::Cpu, Running::Cpu) => "On CPU, only while City PD decides".into(),
        },
    }
}

/// `detail` cut to the most characters the page shows, with an ellipsis when cut.
fn shortened(detail: &str) -> String {
    if detail.chars().count() <= MAX_DETAIL_CHARS {
        return detail.to_owned();
    }
    let mut cut: String = detail.chars().take(MAX_DETAIL_CHARS - 1).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::path::PathBuf;

    use uuid::Uuid;

    use super::{LaneReading, LaneStatus, Running};
    use crate::settings::file::{DecisionModelSettings, ModelDevice};

    const ON: DecisionModelSettings = DecisionModelSettings {
        enabled: true,
        device: ModelDevice::Gpu,
    };

    fn status(requested: ModelDevice, running: Running, detail: &str) -> LaneReading {
        LaneReading::Status(LaneStatus {
            requested,
            running,
            detail: detail.into(),
        })
    }

    #[test]
    fn the_status_line_names_each_case_in_the_agreed_words() {
        for (model, reading, line) in [
            (
                DecisionModelSettings {
                    enabled: false,
                    device: ModelDevice::Gpu,
                },
                status(ModelDevice::Gpu, Running::Gpu, ""),
                "Off; City PD uses its rotation rule",
            ),
            (ON, LaneReading::Missing, "Not started yet"),
            (ON, LaneReading::Unread, "Not started yet"),
            (
                ON,
                status(ModelDevice::Gpu, Running::Cpu, "no CUDA device"),
                "GPU unavailable, using CPU: no CUDA device",
            ),
            (
                ON,
                status(
                    ModelDevice::Gpu,
                    Running::NotInstalled,
                    "no llama-server at /home/a/b",
                ),
                "Not installed; the next launch fetches it. City PD uses its rotation rule",
            ),
            (
                ON,
                status(ModelDevice::Gpu, Running::TooSlow, "no answer in 60 s"),
                "Too slow on this computer; City PD uses its rotation rule",
            ),
            (
                ON,
                status(ModelDevice::Cpu, Running::Off, "server down"),
                "Model not running; City PD uses its rotation rule",
            ),
            (
                ON,
                status(ModelDevice::Gpu, Running::Off, ""),
                "Model not running; City PD uses its rotation rule",
            ),
            (
                ON,
                status(ModelDevice::Gpu, Running::Gpu, ""),
                "On GPU, only while City PD decides",
            ),
            (
                ON,
                status(ModelDevice::Cpu, Running::Cpu, ""),
                "On CPU, only while City PD decides",
            ),
            (
                ON,
                LaneReading::Unreadable("the status file is not valid".into()),
                "Model status unknown: the status file is not valid",
            ),
        ] {
            assert_eq!(
                super::status_line(model, &reading),
                line,
                "{model:?} {reading:?}"
            );
        }
    }

    #[test]
    fn a_long_detail_is_cut_with_an_ellipsis() {
        let line = super::status_line(
            ON,
            &status(ModelDevice::Gpu, Running::Cpu, &"x".repeat(500)),
        );
        assert!(line.ends_with('…'), "{line}");
        assert!(line.chars().count() < 200, "{line}");
    }

    #[test]
    fn the_status_file_is_read_from_json_and_tolerates_unknown_keys() {
        let directory = std::env::temp_dir().join(format!("babylon-lane-{}", Uuid::new_v4()));
        let path = directory.join("decision-lane-status.json");
        assert_eq!(super::read(&path), LaneReading::Missing);
        fs::create_dir_all(&directory).expect("the fixture directory is writable");
        fs::write(
            &path,
            br#"{"requested":"gpu","running":"cpu","detail":"no GPU","updated_unix":5,"pid":7}"#,
        )
        .expect("the fixture file is writable");
        assert_eq!(
            super::read(&path),
            status(ModelDevice::Gpu, Running::Cpu, "no GPU")
        );
        fs::write(&path, br#"{"requested":"tpu"}"#).expect("the fixture file is writable");
        assert!(matches!(super::read(&path), LaneReading::Unreadable(_)));
        fs::write(&path, vec![b' '; 20 * 1024]).expect("the fixture file is writable");
        assert!(
            matches!(super::read(&path), LaneReading::Unreadable(_)),
            "a file over the cap is refused"
        );
        fs::remove_dir_all(directory).expect("the fixture directory exists before removal");
    }

    #[test]
    fn the_status_path_follows_xdg_state_then_home() {
        let os = |value: &str| Some(OsString::from(value));
        assert_eq!(
            super::status_path(os("/state"), os("/home/player")),
            Ok(PathBuf::from("/state/babylon/decision-lane-status.json"))
        );
        assert_eq!(
            super::status_path(None, os("/home/player")),
            Ok(PathBuf::from(
                "/home/player/.local/state/babylon/decision-lane-status.json"
            ))
        );
        assert!(super::status_path(os("state"), None).is_err());
    }
}
