//! Stale excuses in the wiring registry (rule f): a floating row that waits
//! for a pull request goes out of date the day that request merges.
//!
//! A row may say it floats because of an open pull request (`PR #<n>` in its
//! `reason` or `tracking`). Once the history of `HEAD` holds that request's
//! merge, the reason is false: the row either works now or waits for
//! something else, and the check asks for the row to say which.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::repo;
use crate::wiring::entries::Entry;

/// One stale row: its line, and the merged pull request it still waits for.
pub struct Stale {
    pub line: usize,
    pub id: String,
    pub request: String,
}

/// The floating rows that still wait for a pull request already merged into
/// the history of `HEAD` at `root`. Outside a Git checkout nothing is known
/// to have merged, so nothing is stale.
pub fn check(root: &Path, entries: &[Entry]) -> Vec<Stale> {
    let waiting: Vec<(&Entry, String)> = entries
        .iter()
        .filter(|entry| entry.status.floats())
        .flat_map(|entry| {
            awaited(entry)
                .into_iter()
                .map(move |request| (entry, request))
        })
        .collect();
    if waiting.is_empty() {
        return Vec::new();
    }
    let merged = merged_requests(root);
    waiting
        .into_iter()
        .filter(|(_, request)| merged.contains(request))
        .map(|(entry, request)| Stale {
            line: entry.line,
            id: entry.id.clone(),
            request,
        })
        .collect()
}

/// The pull requests a row names as what it waits for.
fn awaited(entry: &Entry) -> BTreeSet<String> {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern =
        PATTERN.get_or_init(|| Regex::new(r"\bPR #([0-9]+)\b").expect("the PR pattern is valid"));
    [entry.reason.as_deref(), entry.tracking.as_deref()]
        .into_iter()
        .flatten()
        .flat_map(|text| pattern.captures_iter(text))
        .map(|found| found[1].to_owned())
        .collect()
}

/// Every pull request whose merge commit, or squashed commit, is an ancestor
/// of `HEAD`.
fn merged_requests(root: &Path) -> BTreeSet<String> {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern = PATTERN.get_or_init(|| {
        Regex::new(r"(?m)^Merge pull request #([0-9]+) from |\(#([0-9]+)\)$")
            .expect("the merge pattern is valid")
    });
    let Ok(output) = repo::git_command()
        .current_dir(root)
        .args(["log", "--format=%s", "HEAD"])
        .output()
    else {
        return BTreeSet::new();
    };
    pattern
        .captures_iter(&String::from_utf8_lossy(&output.stdout))
        .filter_map(|found| found.get(1).or_else(|| found.get(2)))
        .map(|request| request.as_str().to_owned())
        .collect()
}
