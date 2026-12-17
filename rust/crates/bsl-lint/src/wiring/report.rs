//! The registry as Markdown, grouped by status, for `mise run wiring:report`:
//! the floating list in one place, with the check's open findings after it.

use std::fmt::Write;

use crate::repo::Repo;
use crate::wiring::check;
use crate::wiring::entries::{Entry, Status};

/// Render the registry under `roots` (as the check reads it) as Markdown.
///
/// # Errors
/// As the check: an unreadable manifest, an unparsable reached file, or a
/// registry that is not TOML.
pub fn markdown_report(repo: &Repo, roots: &[String]) -> Result<String, String> {
    let survey = check::survey(repo, roots)?;
    let mut out = String::new();
    out.push_str("# Wiring registry\n\n");
    out.push_str(
        "Source: `rust/wiring.toml`. Live means `babylon-runtime` or `babylon-client` reaches the \
         subsystem from non-test code and the player sees it. Everything else is floating.\n\n",
    );
    out.push_str("| Status | Rows |\n| --- | ---: |\n");
    for status in Status::ALL {
        let count = survey
            .entries
            .iter()
            .filter(|entry| entry.status == status)
            .count();
        // Writing into a String cannot fail.
        let _ = writeln!(out, "| {status} | {count} |");
    }
    let _ = writeln!(out, "| **total** | {} |", survey.entries.len());
    let _ = writeln!(
        out,
        "\nThe check detects {} subsystems in code (crates, rule files, phases, event producers); \
         each needs a row. Feature rows are hand-listed.",
        survey.detected.len()
    );
    for status in Status::ALL {
        let mut rows: Vec<&Entry> = survey
            .entries
            .iter()
            .filter(|entry| entry.status == status)
            .collect();
        if rows.is_empty() {
            continue;
        }
        rows.sort_by(|left, right| (left.kind, &left.id).cmp(&(right.kind, &right.id)));
        let _ = writeln!(out, "\n## {status} ({})\n", rows.len());
        if status == Status::Live {
            out.push_str("| Subsystem | Kind | Consumer | Effect |\n| --- | --- | --- | --- |\n");
            for row in rows {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {} |",
                    row.id,
                    row.kind,
                    code(row.consumer.as_ref().map(ToString::to_string)),
                    cell(&row.effect),
                );
            }
        } else {
            out.push_str("| Subsystem | Kind | Reason | Tracking |\n| --- | --- | --- | --- |\n");
            for row in rows {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {} |",
                    row.id,
                    row.kind,
                    cell(row.reason.as_deref().unwrap_or("")),
                    cell(&tracking_cell(row)),
                );
            }
        }
    }
    if !survey.findings.is_empty() {
        let _ = writeln!(
            out,
            "\n## Open check findings ({})\n",
            survey.findings.len()
        );
        for finding in &survey.findings {
            let _ = writeln!(out, "- {}", cell(&finding.to_string()));
        }
    }
    Ok(out)
}

/// The tracking issue, with its target when the row has one.
fn tracking_cell(row: &Entry) -> String {
    let tracking = row.tracking.as_deref().unwrap_or("");
    match &row.target {
        Some(target) => format!("{tracking} (target: {target})"),
        None => tracking.to_owned(),
    }
}

fn code(text: Option<String>) -> String {
    text.map_or_else(String::new, |text| format!("`{text}`"))
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}
