//! The Cargo workspace as the wiring check needs it: each member crate's
//! package name, directory and normal (non-dev, non-build) dependencies on
//! other members, read from the manifests alone, with no build.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use toml::Table;
use toml::Value;

/// The game's two binaries, by package and entry file. A subsystem is live
/// only when one of them reaches it.
pub const GAME_BINARIES: [(&str, &str); 2] = [
    ("babylon-persistence", "src/bin/babylon-runtime.rs"),
    ("babylon-client", "src/main.rs"),
];

/// One workspace member.
#[derive(Debug, Clone)]
pub struct Member {
    pub package: String,
    /// The crate directory relative to the checked root, such as
    /// `rust/crates/babylon-kernel`.
    pub dir: String,
    /// Member packages this one names under `[dependencies]` or
    /// `[target.*.dependencies]`.
    pub dependencies: BTreeSet<String>,
}

/// Every member of `rust/Cargo.toml`, by package name.
///
/// # Errors
/// A string when a manifest cannot be read or parsed, or names no package.
pub fn load(root: &Path) -> Result<BTreeMap<String, Member>, String> {
    let manifest = read_table(&root.join("rust/Cargo.toml"))?;
    let members = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("members"))
        .and_then(Value::as_array)
        .ok_or("rust/Cargo.toml: no [workspace] members list")?;
    let mut raw = Vec::with_capacity(members.len());
    for member in members {
        let relative = member
            .as_str()
            .ok_or("rust/Cargo.toml: a workspace member is not a string")?;
        let dir = format!("rust/{relative}");
        let table = read_table(&root.join(&dir).join("Cargo.toml"))?;
        let package = table
            .get("package")
            .and_then(|package| package.get("name"))
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{dir}/Cargo.toml: no package name"))?
            .to_owned();
        raw.push((package, dir, table));
    }
    let names: BTreeSet<String> = raw.iter().map(|(package, _, _)| package.clone()).collect();
    let mut result = BTreeMap::new();
    for (package, dir, table) in raw {
        let mut dependencies = BTreeSet::new();
        collect_dependencies(table.get("dependencies"), &names, &mut dependencies);
        if let Some(Value::Table(targets)) = table.get("target") {
            for target in targets.values() {
                collect_dependencies(target.get("dependencies"), &names, &mut dependencies);
            }
        }
        result.insert(
            package.clone(),
            Member {
                package,
                dir,
                dependencies,
            },
        );
    }
    Ok(result)
}

/// The members the game binaries link: the binaries' own packages and every
/// member they reach through normal dependencies.
#[must_use]
pub fn game_closure(members: &BTreeMap<String, Member>) -> BTreeSet<String> {
    let mut reached = BTreeSet::new();
    let mut pending: Vec<String> = GAME_BINARIES
        .iter()
        .map(|(package, _)| (*package).to_owned())
        .collect();
    while let Some(package) = pending.pop() {
        if !reached.insert(package.clone()) {
            continue;
        }
        if let Some(member) = members.get(&package) {
            pending.extend(member.dependencies.iter().cloned());
        }
    }
    reached
}

fn collect_dependencies(
    table: Option<&Value>,
    members: &BTreeSet<String>,
    output: &mut BTreeSet<String>,
) {
    let Some(Value::Table(table)) = table else {
        return;
    };
    for (key, value) in table {
        let package = value.get("package").and_then(Value::as_str).unwrap_or(key);
        if members.contains(package) {
            output.insert(package.to_owned());
        }
    }
}

fn read_table(path: &Path) -> Result<Table, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    toml::from_str::<Table>(&text).map_err(|error| format!("{}: {error}", path.display()))
}
