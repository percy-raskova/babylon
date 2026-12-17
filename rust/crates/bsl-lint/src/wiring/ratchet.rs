//! The floating ratchet (ADR109 wiring doctrine, PER-97): the set of rows
//! that float (`off`, `test-only`, `not-built`) may only shrink or hold.
//!
//! The check compares the registry under check with the registry at a base:
//! a row that is new and floats, or that moved from a non-floating status to
//! a floating one, fails unless it names the Linear issue that wires it in
//! (`tracking = "PER-<n>"`) and when (`target`). Rows that floated at the
//! base and still float are left alone, so the ratchet binds only new or
//! changed rows.
//!
//! The base, in order: `WIRING_BASE_FILE` (a registry file, for fixtures),
//! `WIRING_BASE_REF` (a Git ref; CI sets the pull request's base), and, only
//! when the check runs over the repository itself, `origin/dev` if the
//! checkout has it. A ref resolves to its merge base with `HEAD`, so a branch
//! is held to its own changes, not to rows dev added after it forked. A named
//! base that cannot be read is an infrastructure error (the check fails
//! closed); a missing `origin/dev` skips the ratchet.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::repo;
use crate::wiring::entries;
use crate::wiring::entries::{Entry, Status, REGISTRY_PATH};

/// A registry file to compare with; outranks [`BASE_REF_VAR`].
pub const BASE_FILE_VAR: &str = "WIRING_BASE_FILE";
/// A Git ref whose registry to compare with.
pub const BASE_REF_VAR: &str = "WIRING_BASE_REF";
/// The ref a local run of the whole repository compares with, if present.
const DEFAULT_BASE_REF: &str = "origin/dev";

/// The registry the ratchet compares with, and where it came from.
pub struct Base {
    pub label: String,
    pub text: String,
}

/// One ratchet failure: the row's line, what is wrong and the exact fix.
pub struct Breach {
    pub line: usize,
    pub what: String,
    pub fix: String,
}

/// Find the base registry for the tree at `root`.
///
/// `whole_repository` is true when the check runs over the repository
/// itself rather than an explicit root; only then does a missing base ref
/// fall back to `origin/dev`.
///
/// # Errors
/// When `WIRING_BASE_FILE` cannot be read, or `WIRING_BASE_REF` names no
/// commit in the checkout at `root`.
pub fn find_base(root: &Path, whole_repository: bool) -> Result<Option<Base>, String> {
    if let Some(path) = env_value(BASE_FILE_VAR) {
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("{BASE_FILE_VAR}={path}: {error}"))?;
        return Ok(Some(Base { label: path, text }));
    }
    let (reference, named) = match env_value(BASE_REF_VAR) {
        Some(reference) => (reference, true),
        None if whole_repository => (DEFAULT_BASE_REF.to_owned(), false),
        None => return Ok(None),
    };
    let Some(commit) = git_output(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{reference}^{{commit}}"),
        ],
    ) else {
        if named {
            return Err(format!(
                "{BASE_REF_VAR}={reference} names no commit in this checkout; \
                 fetch it (git fetch origin) or unset {BASE_REF_VAR}"
            ));
        }
        return Ok(None);
    };
    let base = git_output(root, &["merge-base", "HEAD", &commit]).unwrap_or(commit);
    let Some(text) = git_output(root, &["show", &format!("{base}:{REGISTRY_PATH}")]) else {
        // The base predates the registry: there is nothing to hold level.
        return Ok(None);
    };
    let short = base.get(..10).unwrap_or(&base);
    Ok(Some(Base {
        label: format!("{reference} (merge base {short})"),
        text,
    }))
}

/// Compare the rows under check with the base registry.
///
/// # Errors
/// When the base registry is not TOML.
pub fn check(entries: &[Entry], base: &Base) -> Result<Vec<Breach>, String> {
    let (base_rows, _) = entries::parse(&base.text)
        .map_err(|error| format!("base registry from {}: {error}", base.label))?;
    let base_status: BTreeMap<&str, Status> = base_rows
        .iter()
        .map(|row| (row.id.as_str(), row.status))
        .collect();
    let mut breaches = Vec::new();
    for entry in entries.iter().filter(|entry| entry.status.floats()) {
        let change = match base_status.get(entry.id.as_str()) {
            None => format!("is a new `{}` row", entry.status),
            Some(before) if !before.floats() => {
                format!("moved from `{before}` to `{}`", entry.status)
            }
            Some(_) => continue,
        };
        let names_issue = entry
            .tracking
            .as_deref()
            .is_some_and(|tracking| per_issue().is_match(tracking));
        if names_issue && entry.target.is_some() {
            continue;
        }
        let mut missing = Vec::new();
        if !names_issue {
            missing.push(
                "set `tracking = \"PER-<n>\"` to the Linear issue that wires it in".to_owned(),
            );
        }
        if entry.target.is_none() {
            missing.push(
                "add `target = \"<Linear milestone, or a YYYY-MM-DD date>\"`: when it gets wired in"
                    .to_owned(),
            );
        }
        breaches.push(Breach {
            line: entry.line,
            what: format!(
                "RATCHET: subsystem `{}` {change} (compared with {}); floating rows may only go down",
                entry.id, base.label
            ),
            fix: format!(
                "{} — or wire it in and set status = \"live\"",
                missing.join("; and ")
            ),
        });
    }
    Ok(breaches)
}

fn per_issue() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"\bPER-[0-9]+\b").expect("the PER pattern is valid"))
}

fn env_value(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Run `git` in `root` and return its trimmed stdout, or `None` on failure.
fn git_output(root: &Path, arguments: &[&str]) -> Option<String> {
    let output = repo::git_command()
        .current_dir(root)
        .args(arguments)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Some(if arguments.first() == Some(&"show") {
        text.into_owned()
    } else {
        text.trim().to_owned()
    })
}
