//! The nationalism guard's gate (ADR171 OQ9, ADR366 R8): the oppressed-nation bourgeois
//! nationalism guard ships before any consciousness wiring reads a nation. Class orientation
//! shipped before the guard while no household carries a nation, so a household may carry one
//! only once the guard's registry row, `feature/nationalism-guard`, is live or god mode.
//!
//! A household carries a nation when a content file declares a field of the household node
//! (`household/...`) or of a household's membership (`:member NodeType/HOUSEHOLD`) whose name holds
//! the word nation, or a word that begins with it (nationality, national). A field must be declared
//! before anything can write it, so the declarations are where a nation first enters.

use std::path::{Path, PathBuf};

use crate::wiring::entries::Entry;

/// The registry row the guard needs.
pub const GUARD_ID: &str = "feature/nationalism-guard";

/// Directories whose content files may declare fields; `*` matches one crate.
const CONTENT_ROOTS: [&str; 2] = ["content", "rust/crates/*/content"];

/// One declaration of a nation on the households, before the guard is wired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Breach {
    /// The content file, relative to the root.
    pub file: String,
    /// Its 1-based line.
    pub line: usize,
    pub field: String,
}

/// Every household nation the content declares while the guard's row is not live or god mode.
///
/// # Errors
/// When a content directory or file cannot be read.
pub fn check(root: &Path, entries: &[Entry]) -> Result<Vec<Breach>, String> {
    if entries
        .iter()
        .any(|entry| entry.id == GUARD_ID && entry.status.claims_reach())
    {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for pattern in CONTENT_ROOTS {
        for directory in expand(root, pattern)? {
            collect(&directory, &mut files)?;
        }
    }
    files.sort();
    let mut breaches = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file)
            .map_err(|error| format!("{}: {error}", file.display()))?;
        let display = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .display()
            .to_string();
        for (index, line) in text.lines().enumerate() {
            if let Some(field) = household_nation(line) {
                breaches.push(Breach {
                    file: display.clone(),
                    line: index + 1,
                    field,
                });
            }
        }
    }
    Ok(breaches)
}

/// The field a line declares on the households with a nation in its name, if it does.
fn household_nation(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix("(deffield")?;
    let field = rest.split_whitespace().next()?;
    let on_household =
        field.starts_with("household/") || line.contains(":member NodeType/HOUSEHOLD");
    let names_nation = field
        .split(['/', '-', '_'])
        .any(|word| word.starts_with("nation"));
    (on_household && names_nation).then(|| field.to_owned())
}

/// The directories one pattern names under `root`, a `*` standing for each crate.
fn expand(root: &Path, pattern: &str) -> Result<Vec<PathBuf>, String> {
    let Some((head, tail)) = pattern.split_once("/*/") else {
        let directory = root.join(pattern);
        return Ok(if directory.is_dir() {
            vec![directory]
        } else {
            Vec::new()
        });
    };
    let parent = root.join(head);
    if !parent.is_dir() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for item in
        std::fs::read_dir(&parent).map_err(|error| format!("{}: {error}", parent.display()))?
    {
        let item = item.map_err(|error| format!("{}: {error}", parent.display()))?;
        let directory = item.path().join(tail);
        if directory.is_dir() {
            found.push(directory);
        }
    }
    Ok(found)
}

/// Every `.bsl` and `.bscn` file under `directory`.
fn collect(directory: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    for item in
        std::fs::read_dir(directory).map_err(|error| format!("{}: {error}", directory.display()))?
    {
        let path = item
            .map_err(|error| format!("{}: {error}", directory.display()))?
            .path();
        if path.is_dir() {
            collect(&path, files)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension == "bsl" || extension == "bscn")
        {
            files.push(path);
        }
    }
    Ok(())
}
