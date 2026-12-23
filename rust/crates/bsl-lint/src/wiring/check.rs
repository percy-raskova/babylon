//! The `wiring` check (`NORTH_STAR.md` "Holism as a test", ADR109): every
//! subsystem in code has a row in `rust/wiring.toml`, and a row that claims
//! the game reaches it names a consumer the game binaries really reach.
//!
//! Detected subsystems (rule a): workspace crates, BSL rule files under
//! `content/` and `rust/crates/*/content/`, the causal-phase slots of
//! `phase_order.rs`, and free functions that return causal events. Rows for
//! them must exist; rows that name them must still match.
//!
//! Reachability (rule b) is static: a consumer file counts when its crate is
//! linked by `babylon-runtime` or `babylon-client` through normal
//! dependencies and the file sits in that crate's non-test module tree, and
//! its non-test code names the consumer symbol. A BSL consumer counts when it
//! is itself a reached rule file. Anchors must resolve (rule c), and a crate
//! neither binary links must not claim to be live (rule d). The floating
//! ratchet (rule e, [`ratchet`]) holds the floating rows level or falling
//! against a base registry. A floating row must not wait for a pull request
//! that has merged (rule f, [`landed`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use syn::visit;
use syn::visit::Visit;
use syn::{Expr, ExprStruct, ItemConst, Lit, Member as FieldMember};

use crate::finding::{Finding, Severity};
use crate::repo::Repo;
use crate::wiring::entries;
use crate::wiring::entries::{Entry, Kind, REGISTRY_PATH};
use crate::wiring::landed;
use crate::wiring::nation_guard;
use crate::wiring::ratchet;
use crate::wiring::source_index::SourceIndex;
use crate::wiring::workspace;
use crate::wiring::workspace::{Member, GAME_BINARIES};

pub const CHECK: &str = "wiring";

/// Where the causal-phase slots live: the file and its slot table.
pub const PHASE_TABLE: (&str, &str) = (
    "rust/crates/babylon-tick/src/phase_order.rs",
    "SYSTEM_SLOTS",
);

/// Directories whose `.bsl` files are rule files; `*` matches one crate.
const RULE_ROOTS: [&str; 2] = ["content", "rust/crates/*/content"];

/// One subsystem found in code.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Detected {
    pub kind: Kind,
    /// The exact `producer` value its row must carry.
    pub key: String,
    pub suggested_id: String,
}

/// Everything the check and the report read from one tree.
pub struct Survey {
    pub entries: Vec<Entry>,
    pub detected: Vec<Detected>,
    pub findings: Vec<Finding>,
}

/// Run the check over the repository, or over one fixture root.
///
/// # Errors
/// An infrastructure error when more than one root is given, the root is not
/// a directory, or a manifest or reached Rust file cannot be read or parsed.
pub fn run(repo: &Repo, roots: &[String]) -> Result<Vec<Finding>, String> {
    Ok(survey(repo, roots)?.findings)
}

/// Read the registry, detect subsystems and run every rule.
///
/// # Errors
/// As [`run`].
pub fn survey(repo: &Repo, roots: &[String]) -> Result<Survey, String> {
    let root = resolve_root(repo, roots)?;
    let registry_display = repo.display_path(&root.join(REGISTRY_PATH));
    let mut context = Context {
        registry_display,
        findings: Vec::new(),
    };
    let Ok(text) = std::fs::read_to_string(root.join(REGISTRY_PATH)) else {
        context.fail(
            1,
            format!("no wiring registry at {REGISTRY_PATH}"),
            "create it with one [[subsystem]] row per crate, rule file, phase and event producer",
        );
        return Ok(Survey {
            entries: Vec::new(),
            detected: Vec::new(),
            findings: context.findings,
        });
    };
    let (entries, faults) = entries::parse(&text)?;
    for fault in faults {
        context.fail(fault.line, fault.what, &fault.fix);
    }
    if let Some(base) = ratchet::find_base(&root, roots.is_empty())? {
        for breach in ratchet::check(&entries, &base)? {
            context.fail(breach.line, breach.what, &breach.fix);
        }
    }
    for stale in landed::check(&root, &entries) {
        context.fail(
            stale.line,
            format!(
                "subsystem `{}` waits for PR #{}, which has merged",
                stale.id, stale.request
            ),
            "set status = \"live\" with its consumer if the game reaches it now, or say what it \
             still waits for",
        );
    }
    let members = workspace::load(&root)?;
    let closure = workspace::game_closure(&members);
    let mut index = SourceIndex::new(&root);
    let reachable = reachable_files(&mut index, &members, &closure)?;
    let detected = detect(&root, &mut index, &members)?;
    let included = included_rule_files(&index, &reachable);

    check_registered(&mut context, &entries, &detected);
    for breach in nation_guard::check(&root, &entries)? {
        context.findings.push(Finding {
            check: CHECK,
            file: repo.display_path(&root.join(&breach.file)),
            line: breach.line,
            what: format!(
                "`{}` gives the households a nation before the nationalism guard ships \
                 (ADR171 OQ9, ADR366 R8)",
                breach.field
            ),
            evidence: format!(
                "fix: build the guard the Director defines and register it as `{}` (live or \
                 god-mode) before any household carries a nation",
                nation_guard::GUARD_ID
            ),
            severity: Severity::Fail,
        });
    }
    for entry in &entries {
        let producer_ok = check_anchor(&mut context, &root, &mut index, entry, "producer");
        let consumer_ok = check_anchor(&mut context, &root, &mut index, entry, "consumer");
        if producer_ok {
            check_still_detected(&mut context, entry, &detected);
        }
        if consumer_ok && entry.status.claims_reach() {
            check_consumer_reach(&mut context, &index, &reachable, &entries, entry);
        }
        match entry.kind {
            Kind::Crate => check_crate(&mut context, &members, &closure, entry),
            Kind::RuleFile => check_rule_file(&mut context, &included, entry),
            Kind::Phase | Kind::Event | Kind::Feature => {}
        }
    }
    let mut findings = context.findings;
    findings.sort_by(|left, right| {
        (&left.file, left.line, &left.what).cmp(&(&right.file, right.line, &right.what))
    });
    Ok(Survey {
        entries,
        detected,
        findings,
    })
}

struct Context {
    registry_display: String,
    findings: Vec<Finding>,
}

impl Context {
    fn fail(&mut self, line: usize, what: String, fix: &str) {
        self.findings.push(Finding {
            check: CHECK,
            file: self.registry_display.clone(),
            line,
            what,
            evidence: format!("fix: {fix}"),
            severity: Severity::Fail,
        });
    }
}

fn resolve_root(repo: &Repo, roots: &[String]) -> Result<PathBuf, String> {
    if roots.len() > 1 {
        return Err("wiring accepts zero or one root".to_owned());
    }
    let requested = roots
        .first()
        .map_or_else(|| repo.root.clone(), PathBuf::from);
    let root = if requested.is_absolute() {
        requested
    } else {
        repo.root.join(requested)
    };
    if root.is_dir() {
        Ok(root)
    } else {
        Err(format!(
            "{}: wiring root is not a directory",
            root.display()
        ))
    }
}

/// Files the game binaries reach: each linked crate's library tree, and the
/// two binaries' own entry trees.
fn reachable_files(
    index: &mut SourceIndex,
    members: &BTreeMap<String, Member>,
    closure: &BTreeSet<String>,
) -> Result<BTreeSet<String>, String> {
    let mut reached = BTreeSet::new();
    for package in closure {
        let Some(member) = members.get(package) else {
            continue;
        };
        reached.extend(index.tree(&format!("{}/src/lib.rs", member.dir))?);
    }
    for (package, entry) in GAME_BINARIES {
        let member = members
            .get(package)
            .ok_or_else(|| format!("game binary package `{package}` is not a workspace member"))?;
        let path = format!("{}/{entry}", member.dir);
        if !index.tree(&path)?.contains(&path) {
            return Err(format!("game binary entry {path} does not exist"));
        }
        reached.extend(index.tree(&path)?);
    }
    Ok(reached)
}

fn detect(
    root: &Path,
    index: &mut SourceIndex,
    members: &BTreeMap<String, Member>,
) -> Result<Vec<Detected>, String> {
    let mut detected = BTreeSet::new();
    for member in members.values() {
        detected.insert(Detected {
            kind: Kind::Crate,
            key: member.dir.clone(),
            suggested_id: format!("crate/{}", member.package),
        });
        for entry in crate_roots(root, &member.dir) {
            for file in index.tree(&entry)? {
                let Some(summary) = index.summary(&file) else {
                    continue;
                };
                for function in &summary.event_fns {
                    detected.insert(Detected {
                        kind: Kind::Event,
                        key: format!("{file}::{function}"),
                        suggested_id: format!("event/{function}"),
                    });
                }
            }
        }
    }
    for file in rule_files(root)? {
        let stem = Path::new(&file)
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let parent = Path::new(&file)
            .parent()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        detected.insert(Detected {
            kind: Kind::RuleFile,
            key: file.clone(),
            suggested_id: format!("rule/{parent}/{stem}"),
        });
    }
    for slot in phase_slots(root)? {
        detected.insert(Detected {
            kind: Kind::Phase,
            key: format!("{}::{slot}", PHASE_TABLE.0),
            suggested_id: format!("phase/{slot}"),
        });
    }
    Ok(detected.into_iter().collect())
}

/// A crate's library, main and `src/bin/*.rs` roots that exist.
fn crate_roots(root: &Path, dir: &str) -> Vec<String> {
    let mut roots = Vec::new();
    for candidate in ["src/lib.rs", "src/main.rs"] {
        if root.join(dir).join(candidate).is_file() {
            roots.push(format!("{dir}/{candidate}"));
        }
    }
    if let Ok(entries) = std::fs::read_dir(root.join(dir).join("src/bin")) {
        let mut bins: Vec<String> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| has_extension(name, "rs"))
            .map(|name| format!("{dir}/src/bin/{name}"))
            .collect();
        bins.sort();
        roots.extend(bins);
    }
    roots
}

fn rule_files(root: &Path) -> Result<Vec<String>, String> {
    let mut directories = Vec::new();
    for pattern in RULE_ROOTS {
        if let Some((prefix, suffix)) = pattern.split_once("/*/") {
            let Ok(entries) = std::fs::read_dir(root.join(prefix)) else {
                continue;
            };
            for entry in entries.filter_map(Result::ok) {
                let name = entry.file_name().to_string_lossy().into_owned();
                directories.push(format!("{prefix}/{name}/{suffix}"));
            }
        } else {
            directories.push(pattern.to_owned());
        }
    }
    let mut files = Vec::new();
    for directory in directories {
        collect_bsl(root, &directory, &mut files)?;
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn collect_bsl(root: &Path, directory: &str, output: &mut Vec<String>) -> Result<(), String> {
    let Ok(entries) = std::fs::read_dir(root.join(directory)) else {
        return Ok(());
    };
    for entry in entries {
        let entry = entry.map_err(|error| format!("{directory}: {error}"))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let relative = format!("{directory}/{name}");
        let kind = entry
            .file_type()
            .map_err(|error| format!("{relative}: {error}"))?;
        if kind.is_dir() {
            collect_bsl(root, &relative, output)?;
        } else if has_extension(&name, "bsl") {
            output.push(relative);
        }
    }
    Ok(())
}

/// The `name` of every slot in the phase table.
fn phase_slots(root: &Path) -> Result<Vec<String>, String> {
    struct Slots {
        table: &'static str,
        inside: bool,
        names: Vec<String>,
    }
    impl<'ast> Visit<'ast> for Slots {
        fn visit_item_const(&mut self, item: &'ast ItemConst) {
            let previous = self.inside;
            self.inside = item.ident == self.table;
            visit::visit_item_const(self, item);
            self.inside = previous;
        }

        fn visit_expr_struct(&mut self, expression: &'ast ExprStruct) {
            if self.inside {
                for field in &expression.fields {
                    let FieldMember::Named(name) = &field.member else {
                        continue;
                    };
                    if name != "name" {
                        continue;
                    }
                    if let Expr::Lit(literal) = &field.expr {
                        if let Lit::Str(text) = &literal.lit {
                            self.names.push(text.value());
                        }
                    }
                }
            }
            visit::visit_expr_struct(self, expression);
        }
    }
    let (path, table) = PHASE_TABLE;
    let text =
        std::fs::read_to_string(root.join(path)).map_err(|error| format!("{path}: {error}"))?;
    let file = syn::parse_file(&text).map_err(|error| format!("{path}: {error}"))?;
    let mut slots = Slots {
        table,
        inside: false,
        names: Vec::new(),
    };
    slots.visit_file(&file);
    if slots.names.is_empty() {
        return Err(format!("{path}: no `name` fields found in `{table}`"));
    }
    Ok(slots.names)
}

/// Rule files that reached non-test code includes with `include_str!` or
/// `include_bytes!` (any string literal ending `.bsl`, resolved against the
/// including file's directory).
fn included_rule_files(index: &SourceIndex, reachable: &BTreeSet<String>) -> BTreeSet<String> {
    let mut included = BTreeSet::new();
    for file in reachable {
        let Some(summary) = index.summary(file) else {
            continue;
        };
        let parent = Path::new(file).parent().unwrap_or_else(|| Path::new(""));
        for literal in &summary.literals {
            if has_extension(literal, "bsl") {
                if let Some(path) = normalize(&parent.join(literal)) {
                    included.insert(path);
                }
            }
        }
    }
    included
}

fn normalize(path: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts.join("/"))
}

fn check_registered(context: &mut Context, entries: &[Entry], detected: &[Detected]) {
    let mut registered: BTreeMap<String, Vec<&Entry>> = BTreeMap::new();
    for entry in entries {
        if let Some(producer) = &entry.producer {
            registered
                .entry(producer.to_string())
                .or_default()
                .push(entry);
        }
    }
    for found in detected {
        match registered.get(&found.key) {
            None => context.fail(
                1,
                format!("unregistered {}: {}", found.kind, found.key),
                &format!(
                    "add a row: [[subsystem]] id = \"{}\" kind = \"{}\" producer = \"{}\" \
                     status = \"live|god-mode|off|test-only|tooling|not-built\" effect = \"...\" \
                     (+ consumer for live/god-mode/off; + reason and tracking unless live)",
                    found.suggested_id, found.kind, found.key
                ),
            ),
            Some(rows) => {
                for row in rows.iter().filter(|row| row.kind != found.kind) {
                    context.fail(
                        row.line,
                        format!(
                            "subsystem `{}` has kind `{}` but its producer is a detected {}",
                            row.id, row.kind, found.kind
                        ),
                        &format!("set kind = \"{}\"", found.kind),
                    );
                }
            }
        }
    }
}

fn check_still_detected(context: &mut Context, entry: &Entry, detected: &[Detected]) {
    if entry.kind == Kind::Feature {
        return;
    }
    let Some(producer) = &entry.producer else {
        return;
    };
    let key = producer.to_string();
    if detected
        .iter()
        .any(|found| found.kind == entry.kind && found.key == key)
    {
        return;
    }
    let shape = match entry.kind {
        Kind::Crate => "a workspace member directory listed in rust/Cargo.toml",
        Kind::RuleFile => "a .bsl file under content/ or rust/crates/*/content/",
        Kind::Phase => "phase_order.rs::<slot name> for a slot in SYSTEM_SLOTS",
        Kind::Event => "<file.rs>::<fn> for a non-test pub free fn returning CausalEvent or an ...Events bundle",
        Kind::Feature => "",
    };
    context.fail(
        entry.line,
        format!(
            "subsystem `{}` names producer {key}, which the {} detector does not find",
            entry.id, entry.kind
        ),
        &format!(
            "point producer at {shape}, or set kind = \"feature\" for a hand-listed capability"
        ),
    );
}

/// Rule (c): the anchor's path exists and its symbol is still there.
/// Returns whether the anchor is present and resolves.
fn check_anchor(
    context: &mut Context,
    root: &Path,
    index: &mut SourceIndex,
    entry: &Entry,
    field: &str,
) -> bool {
    let anchor = if field == "producer" {
        &entry.producer
    } else {
        &entry.consumer
    };
    let Some(anchor) = anchor else {
        return false;
    };
    let full = root.join(&anchor.path);
    if full.is_dir() {
        if let Some(symbol) = &anchor.symbol {
            context.fail(
                entry.line,
                format!(
                    "subsystem `{}`: {field} {} names symbol `{symbol}` on a directory",
                    entry.id, anchor.path
                ),
                &format!("drop `::{symbol}`, or point {field} at the file that defines it"),
            );
            return false;
        }
        return true;
    }
    if !full.is_file() {
        context.fail(
            entry.line,
            format!(
                "subsystem `{}`: {field} path {} no longer exists",
                entry.id, anchor.path
            ),
            &format!("update {field} to the file's current path, or remove the row if the subsystem is gone"),
        );
        return false;
    }
    let Some(symbol) = &anchor.symbol else {
        return true;
    };
    let present = if has_extension(&anchor.path, "rs") {
        match index.file(&anchor.path) {
            Ok(summary) => summary.names(symbol),
            Err(error) => {
                context.fail(
                    entry.line,
                    format!(
                        "subsystem `{}`: {field} {anchor} cannot be parsed: {error}",
                        entry.id
                    ),
                    "point the anchor at a Rust file that parses",
                );
                return false;
            }
        }
    } else {
        std::fs::read_to_string(&full).is_ok_and(|text| text_names(&text, symbol))
    };
    if !present {
        context.fail(
            entry.line,
            format!(
                "subsystem `{}`: {field} symbol `{symbol}` does not appear in {} outside #[cfg(test)]",
                entry.id, anchor.path
            ),
            &format!(
                "rename `{symbol}` to the symbol's current name, or point {field} at the non-test file that holds it"
            ),
        );
    }
    present
}

/// Rule (b): a row that claims reach names a consumer the game reaches.
fn check_consumer_reach(
    context: &mut Context,
    index: &SourceIndex,
    reachable: &BTreeSet<String>,
    entries: &[Entry],
    entry: &Entry,
) {
    let Some(consumer) = &entry.consumer else {
        return;
    };
    let status = entry.status;
    if has_extension(&consumer.path, "bsl") {
        let live_rule = entries.iter().any(|other| {
            other.kind == Kind::RuleFile
                && other.status.claims_reach()
                && other
                    .producer
                    .as_ref()
                    .is_some_and(|producer| producer.path == consumer.path)
        });
        if !live_rule {
            context.fail(
                entry.line,
                format!(
                    "subsystem `{}` is `{status}` but its consumer {} is not a rule-file row with status live, god-mode or off",
                    entry.id, consumer.path
                ),
                "point consumer at a rule file the game loads, or set status to test-only or not-built with a reason and tracking",
            );
        }
        return;
    }
    if !has_extension(&consumer.path, "rs") {
        context.fail(
            entry.line,
            format!(
                "subsystem `{}`: consumer {} is neither Rust source nor a BSL rule file",
                entry.id, consumer.path
            ),
            "point consumer at <file.rs>::<symbol> in non-test code the game binaries reach",
        );
        return;
    }
    let Some(symbol) = &consumer.symbol else {
        context.fail(
            entry.line,
            format!(
                "subsystem `{}`: consumer {} names no symbol",
                entry.id, consumer.path
            ),
            "write consumer as <file.rs>::<symbol>, the call, type or include that uses the subsystem",
        );
        return;
    };
    if !reachable.contains(&consumer.path) {
        context.fail(
            entry.line,
            format!(
                "subsystem `{}` is `{status}` but no game binary reaches its consumer {}",
                entry.id, consumer.path
            ),
            "the file must sit in the non-test module tree of a crate babylon-runtime or babylon-client links; \
             point consumer at such a call site, or set status to test-only (or not-built) with a reason and tracking",
        );
        return;
    }
    let names = index
        .summary(&consumer.path)
        .is_some_and(|summary| summary.names(symbol));
    if !names {
        context.fail(
            entry.line,
            format!(
                "subsystem `{}` is `{status}` but {} names `{symbol}` only under #[cfg(test)] or not at all",
                entry.id, consumer.path
            ),
            "point consumer at the non-test call site, or set status to test-only with a reason and tracking",
        );
    }
}

/// Rule (d), both ways: a crate neither binary links must not claim reach,
/// and a crate they link must not claim it is unreached.
fn check_crate(
    context: &mut Context,
    members: &BTreeMap<String, Member>,
    closure: &BTreeSet<String>,
    entry: &Entry,
) {
    let Some(producer) = &entry.producer else {
        return;
    };
    let Some(member) = members.values().find(|member| member.dir == producer.path) else {
        return;
    };
    let linked = closure.contains(&member.package);
    if !linked && entry.status.claims_reach() {
        context.fail(
            entry.line,
            format!(
                "crate `{}` is `{}` but neither babylon-runtime nor babylon-client depends on it (normal dependencies)",
                member.package, entry.status
            ),
            "set status to tooling, test-only or not-built with a reason and tracking, \
             or add it as a [dependencies] entry of a crate the game links",
        );
    }
    if linked && !entry.status.claims_reach() {
        context.fail(
            entry.line,
            format!(
                "crate `{}` is `{}` but the game binaries link it",
                member.package, entry.status
            ),
            "set status to live (or god-mode / off) and name a consumer that uses it",
        );
    }
}

/// Rule (b) for rule files, both ways: a rule file claims reach exactly when
/// reached non-test code includes it.
fn check_rule_file(context: &mut Context, included: &BTreeSet<String>, entry: &Entry) {
    let Some(producer) = &entry.producer else {
        return;
    };
    let loaded = included.contains(&producer.path);
    if entry.status.claims_reach() && !loaded {
        context.fail(
            entry.line,
            format!(
                "rule file {} is `{}` but no non-test code the game binaries reach includes it",
                producer.path, entry.status
            ),
            "add it to a live content set (include_bytes! in the national preset), \
             or set status to test-only with a reason and tracking",
        );
    }
    if loaded && !entry.status.claims_reach() {
        context.fail(
            entry.line,
            format!(
                "rule file {} is `{}` but non-test code the game binaries reach includes it",
                producer.path, entry.status
            ),
            "set status to live (or god-mode / off) and name the including file as consumer",
        );
    }
}

/// Whether non-Rust text names `symbol` as a whole word (or, for a symbol
/// with path punctuation, as a substring).
fn text_names(text: &str, symbol: &str) -> bool {
    if !symbol
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '_' || character == '-')
    {
        return text.contains(symbol);
    }
    let word =
        |character: char| character.is_ascii_alphanumeric() || character == '_' || character == '-';
    text.match_indices(symbol).any(|(start, _)| {
        let before = text[..start].chars().next_back();
        let after = text[start + symbol.len()..].chars().next();
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

/// Whether `path` ends in `.{extension}`, exactly as written.
fn has_extension(path: &str, extension: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|found| found == extension)
}
