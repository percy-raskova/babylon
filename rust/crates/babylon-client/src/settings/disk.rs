//! Where the player's files live, and the capped read and atomic write they share.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use uuid::Uuid;

/// The base directory of one XDG kind: the XDG variable when it is set and not empty, else
/// `fallback` under `$HOME`. A relative base is refused, as the XDG rules require.
///
/// # Errors
/// Refuses when neither variable names a directory, or the one used is relative.
pub(crate) fn base_directory(
    xdg: Option<OsString>,
    home: Option<OsString>,
    fallback: &str,
) -> Result<PathBuf, String> {
    let base = match xdg.filter(|value| !value.is_empty()) {
        Some(value) => PathBuf::from(value),
        None => PathBuf::from(
            home.filter(|value| !value.is_empty())
                .ok_or_else(|| "No home directory is set.".to_owned())?,
        )
        .join(fallback),
    };
    if !base.is_absolute() {
        return Err("The personal settings directory must be absolute.".into());
    }
    Ok(base.join("babylon"))
}

/// The bytes of a file of at most `limit` bytes, or `None` when the file does not exist.
///
/// # Errors
/// Refuses an unreadable file and a file larger than `limit`.
pub(crate) fn read_capped(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("the file cannot be read".into()),
    };
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "the file cannot be read".to_owned())?;
    if u64::try_from(bytes.len()).map_or(true, |length| length > limit) {
        return Err(format!("the file is larger than {limit} bytes"));
    }
    Ok(Some(bytes))
}

/// Writes `bytes` to `path` whole or not at all: a private temporary file in the same
/// directory, synced, then renamed over the old file.
///
/// # Errors
/// Refuses when the directory cannot be made or the file cannot be written or renamed. The
/// temporary file is removed on failure.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "the settings directory is unavailable".to_owned())?;
    fs::create_dir_all(parent).map_err(|_| "the settings directory cannot be made".to_owned())?;
    let temporary = parent.join(format!(".settings-{}.tmp", Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temporary)
        .map_err(|_| "the settings file cannot be written".to_owned())?;
    let result = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(|_| "the settings file cannot be written".to_owned())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::path::PathBuf;

    use uuid::Uuid;

    #[test]
    fn the_xdg_directory_wins_and_home_is_the_fallback() {
        let os = |value: &str| Some(OsString::from(value));
        assert_eq!(
            super::base_directory(os("/xdg/config"), os("/home/player"), ".config"),
            Ok(PathBuf::from("/xdg/config/babylon"))
        );
        assert_eq!(
            super::base_directory(None, os("/home/player"), ".config"),
            Ok(PathBuf::from("/home/player/.config/babylon"))
        );
        assert_eq!(
            super::base_directory(os(""), os("/home/player"), ".local/state"),
            Ok(PathBuf::from("/home/player/.local/state/babylon")),
            "an empty XDG variable counts as unset"
        );
    }

    #[test]
    fn a_relative_or_missing_base_is_refused() {
        let os = |value: &str| Some(OsString::from(value));
        assert!(
            super::base_directory(os("relative/config"), os("/home/player"), ".config").is_err()
        );
        assert!(super::base_directory(None, os("relative-home"), ".config").is_err());
        assert!(super::base_directory(None, None, ".config").is_err());
        assert!(super::base_directory(os(""), os(""), ".config").is_err());
    }

    #[test]
    fn a_capped_read_refuses_a_larger_file_and_reports_a_missing_one() {
        let directory = std::env::temp_dir().join(format!("babylon-disk-{}", Uuid::new_v4()));
        let path = directory.join("babylon").join("file");
        assert_eq!(super::read_capped(&path, 8), Ok(None));
        super::write_atomic(&path, b"12345678").expect("the fixture directory is writable");
        assert_eq!(super::read_capped(&path, 8), Ok(Some(b"12345678".to_vec())));
        super::write_atomic(&path, b"123456789").expect("the fixture directory is writable");
        assert!(
            super::read_capped(&path, 8).is_err(),
            "nine bytes exceed a cap of eight"
        );
        let left: Vec<_> = fs::read_dir(path.parent().expect("the file has a directory"))
            .expect("the fixture directory is readable")
            .collect();
        assert_eq!(left.len(), 1, "no temporary file is left behind");
        fs::remove_dir_all(directory).expect("the fixture directory exists before removal");
    }
}
