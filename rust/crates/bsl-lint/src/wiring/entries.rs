//! The wiring registry file, `rust/wiring.toml`: one `[[subsystem]]` table per
//! subsystem, read into [`Entry`] rows with every schema fault reported as a
//! finding rather than an early exit, so one run lists every row to fix.

use std::collections::BTreeSet;
use std::fmt;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::str::FromStr;

use toml::Table;
use toml::Value;

/// The registry path, relative to the checked root.
pub const REGISTRY_PATH: &str = "rust/wiring.toml";

/// What sort of subsystem a row names. The first four are detected in code;
/// `Feature` rows are hand-listed player-facing capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Crate,
    RuleFile,
    Phase,
    Event,
    Feature,
}

impl Kind {
    pub const ALL: [Self; 5] = [
        Self::Crate,
        Self::RuleFile,
        Self::Phase,
        Self::Event,
        Self::Feature,
    ];

    /// The spelling the registry file uses.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Crate => "crate",
            Self::RuleFile => "rule-file",
            Self::Phase => "phase",
            Self::Event => "event",
            Self::Feature => "feature",
        }
    }
}

impl FromStr for Kind {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
            .ok_or(())
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.as_str())
    }
}

/// How far a subsystem reaches the game a player runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// Reached by the runtime or the client and seen by the player.
    Live,
    /// Reached by the client, but only god mode (the development view) shows it.
    GodMode,
    /// Reached by the live path, but a default setting or mode turns it off.
    Off,
    /// Only tests (or the subsystem's own tests) reach it.
    TestOnly,
    /// Developer tooling, never part of the game.
    Tooling,
    /// Planned or held on an unmerged branch; nothing on this branch builds it.
    NotBuilt,
}

impl Status {
    pub const ALL: [Self; 6] = [
        Self::Live,
        Self::GodMode,
        Self::Off,
        Self::TestOnly,
        Self::Tooling,
        Self::NotBuilt,
    ];

    /// The spelling the registry file uses.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::GodMode => "god-mode",
            Self::Off => "off",
            Self::TestOnly => "test-only",
            Self::Tooling => "tooling",
            Self::NotBuilt => "not-built",
        }
    }

    /// Whether the row claims the shipped game reaches it, so its consumer
    /// must be reachable from a game binary.
    #[must_use]
    pub const fn claims_reach(self) -> bool {
        matches!(self, Self::Live | Self::GodMode | Self::Off)
    }

    /// Whether the row floats: built (or planned) but not in front of the
    /// player by default. The ratchet holds these rows level or falling.
    /// God mode is the development view the Director plays, and tooling is
    /// never game code, so neither floats.
    #[must_use]
    pub const fn floats(self) -> bool {
        matches!(self, Self::Off | Self::TestOnly | Self::NotBuilt)
    }
}

impl FromStr for Status {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == text)
            .ok_or(())
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.as_str())
    }
}

/// A `path` or `path::symbol` reference into the checked tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchor {
    pub path: String,
    pub symbol: Option<String>,
}

impl Anchor {
    /// Split `path::symbol` at its first `::`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        match text.split_once("::") {
            Some((path, symbol)) => Self {
                path: path.to_owned(),
                symbol: Some(symbol.to_owned()),
            },
            None => Self {
                path: text.to_owned(),
                symbol: None,
            },
        }
    }
}

impl fmt::Display for Anchor {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match &self.symbol {
            Some(symbol) => write!(f, "{}::{symbol}", self.path),
            None => f.write_str(&self.path),
        }
    }
}

/// One `[[subsystem]]` row.
#[derive(Debug, Clone)]
pub struct Entry {
    pub id: String,
    pub kind: Kind,
    pub status: Status,
    pub producer: Option<Anchor>,
    pub consumer: Option<Anchor>,
    pub effect: String,
    pub reason: Option<String>,
    pub tracking: Option<String>,
    /// When a floating row gets wired in: a Linear milestone or a date. The
    /// ratchet requires it on a row that newly floats.
    pub target: Option<String>,
    /// The 1-based line of the row's `id` key, for findings.
    pub line: usize,
}

/// A schema fault in one row, with the line to point at.
#[derive(Debug, Clone)]
pub struct SchemaFault {
    pub line: usize,
    pub what: String,
    pub fix: String,
}

const KNOWN_KEYS: [&str; 9] = [
    "id", "kind", "status", "producer", "consumer", "effect", "reason", "tracking", "target",
];

/// Parse the registry text into its rows and its schema faults.
///
/// # Errors
/// A string when the text is not TOML or has no `subsystem` array; every
/// row-level fault is a [`SchemaFault`] instead.
pub fn parse(text: &str) -> Result<(Vec<Entry>, Vec<SchemaFault>), String> {
    let table =
        toml::from_str::<Table>(text).map_err(|error| format!("{REGISTRY_PATH}: {error}"))?;
    for key in table.keys() {
        if key != "subsystem" {
            return Err(format!(
                "{REGISTRY_PATH}: unknown top-level key `{key}`; the file holds only `[[subsystem]]` rows"
            ));
        }
    }
    let rows = match table.get("subsystem") {
        Some(Value::Array(rows)) => rows.as_slice(),
        Some(_) => {
            return Err(format!(
                "{REGISTRY_PATH}: `subsystem` must be an array of tables"
            ))
        }
        None => &[],
    };
    let id_lines = id_lines(text);
    let mut entries = Vec::with_capacity(rows.len());
    let mut faults = Vec::new();
    let mut seen = BTreeSet::new();
    for (index, row) in rows.iter().enumerate() {
        let Value::Table(row) = row else {
            faults.push(SchemaFault {
                line: 1,
                what: format!("subsystem row {} is not a table", index + 1),
                fix: "write each row as a `[[subsystem]]` table".to_owned(),
            });
            continue;
        };
        let id = text_field(row, "id").unwrap_or_default();
        let line = id_lines.get(index).copied().unwrap_or(1);
        if let Some(entry) = parse_row(row, &id, line, &mut faults) {
            if !seen.insert(entry.id.clone()) {
                faults.push(SchemaFault {
                    line,
                    what: format!("duplicate subsystem id `{}`", entry.id),
                    fix: "give each row its own id, or merge the two rows".to_owned(),
                });
            }
            entries.push(entry);
        }
    }
    Ok((entries, faults))
}

fn parse_row(row: &Table, id: &str, line: usize, faults: &mut Vec<SchemaFault>) -> Option<Entry> {
    let label = if id.is_empty() { "<no id>" } else { id };
    let mut fault = |what: String, fix: &str| {
        faults.push(SchemaFault {
            line,
            what: format!("subsystem `{label}`: {what}"),
            fix: fix.to_owned(),
        });
    };
    for key in row.keys() {
        if !KNOWN_KEYS.contains(&key.as_str()) {
            fault(
                format!("unknown key `{key}`"),
                "use only id, kind, status, producer, consumer, effect, reason, tracking, target",
            );
        }
    }
    for key in KNOWN_KEYS {
        if row.get(key).is_some_and(|value| !value.is_str()) {
            fault(format!("`{key}` must be a string"), "quote the value");
        }
    }
    if id.is_empty() {
        fault("missing `id`".to_owned(), "add `id = \"<kind>/<name>\"`");
    }
    let kind_text = text_field(row, "kind").unwrap_or_default();
    let Ok(kind) = kind_text.parse::<Kind>() else {
        fault(
            format!("kind `{kind_text}` is not one of crate, rule-file, phase, event, feature"),
            "set `kind` to one of crate, rule-file, phase, event, feature",
        );
        return None;
    };
    let status_text = text_field(row, "status").unwrap_or_default();
    let Ok(status) = status_text.parse::<Status>() else {
        fault(
            format!(
                "status `{status_text}` is not one of live, god-mode, off, test-only, tooling, not-built"
            ),
            "set `status` to one of live, god-mode, off, test-only, tooling, not-built",
        );
        return None;
    };
    let effect = text_field(row, "effect").unwrap_or_default();
    if effect.trim().is_empty() {
        fault(
            "missing `effect`".to_owned(),
            "add `effect = \"...\"`: what the player or god mode sees when it works",
        );
    }
    let reason = text_field(row, "reason").filter(|text| !text.trim().is_empty());
    let tracking = text_field(row, "tracking").filter(|text| !text.trim().is_empty());
    let target = text_field(row, "target").filter(|text| !text.trim().is_empty());
    if status != Status::Live && reason.is_none() {
        fault(
            format!("status `{status}` needs a `reason`"),
            "add `reason = \"...\"`: why it is not live, and what wiring it in takes",
        );
    }
    if status != Status::Live && tracking.is_none() {
        fault(
            format!("status `{status}` needs `tracking`"),
            "add `tracking = \"PER-123\"` (or a PR number or an owner)",
        );
    }
    let producer = text_field(row, "producer").map(|text| Anchor::parse(&text));
    let consumer = text_field(row, "consumer").map(|text| Anchor::parse(&text));
    if producer.is_none() && (kind != Kind::Feature || status != Status::NotBuilt) {
        fault(
            "missing `producer`".to_owned(),
            "add `producer = \"<path>\"` or `\"<path>::<symbol>\"`: where the subsystem is defined",
        );
    }
    if consumer.is_none() && status.claims_reach() {
        fault(
            format!("status `{status}` needs a `consumer`"),
            "add `consumer = \"<file.rs>::<symbol>\"`: the non-test code the game reaches that uses it",
        );
    }
    Some(Entry {
        id: id.to_owned(),
        kind,
        status,
        producer,
        consumer,
        effect,
        reason,
        tracking,
        target,
        line,
    })
}

fn text_field(row: &Table, key: &str) -> Option<String> {
    row.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// The line of each row's `id = ` key, in file order; rows are found by
/// their `[[subsystem]]` header so a row without an id still keeps its place.
fn id_lines(text: &str) -> Vec<usize> {
    let mut lines = Vec::new();
    let mut header = None;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed == "[[subsystem]]" {
            if let Some(start) = header.take() {
                lines.push(start);
            }
            header = Some(index + 1);
        } else if (trimmed.starts_with("id ") || trimmed.starts_with("id=")) && header.is_some() {
            lines.push(index + 1);
            header = None;
        }
    }
    if let Some(start) = header {
        lines.push(start);
    }
    lines
}
