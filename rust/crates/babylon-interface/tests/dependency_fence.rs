//! The interface crate depends on Bevy only: no `babylon-*` crate.

use std::fs;
use std::path::Path;

/// Every line of `manifest` that names a `babylon-*` crate as a dependency.
///
/// Caught: a plain entry in a dependency table (`babylon-x = ...`), a table
/// header that names it (`[dependencies.babylon-x]`, and the dev, build and
/// target forms of it), and a renamed dependency (`x = { package = "babylon-x" }`
/// or a `package = "babylon-x"` line inside a named dependency table).
fn babylon_dependency_lines(manifest: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut in_dependency_table = false;
    for line in manifest.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            let header = header.trim_end_matches(']').trim_matches('[');
            in_dependency_table = names_dependency_table(header);
            if let Some(name) = dependency_named_by(header) {
                if is_babylon(name) {
                    found.push(line.to_owned());
                }
            }
        } else if in_dependency_table && (is_babylon(key_of(line)) || renames_to_babylon(line)) {
            found.push(line.to_owned());
        }
    }
    found
}

/// The three kinds of dependency table a header can open or name into.
const TABLE_KINDS: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// Whether a header opens a dependency table or a table for one dependency:
/// `dependencies`, `target.<cfg>.dev-dependencies`, `dependencies.<name>`.
fn names_dependency_table(header: &str) -> bool {
    TABLE_KINDS.iter().any(|kind| {
        header == *kind
            || header.ends_with(&format!(".{kind}"))
            || header.starts_with(&format!("{kind}."))
            || header.contains(&format!(".{kind}."))
    })
}

/// The dependency a header names, as in `[target.x.dependencies.<name>]`.
fn dependency_named_by(header: &str) -> Option<&str> {
    TABLE_KINDS.iter().find_map(|kind| {
        let marker = format!("{kind}.");
        let at = if header.starts_with(&marker) {
            Some(0)
        } else {
            header.find(&format!(".{marker}")).map(|dot| dot + 1)
        };
        at.map(|start| header[start + marker.len()..].trim_matches(['"', '\'']))
    })
}

/// The key of a `key = value` line, without quotes.
fn key_of(line: &str) -> &str {
    line.split('=')
        .next()
        .unwrap_or_default()
        .trim()
        .trim_matches(['"', '\''])
}

fn is_babylon(name: &str) -> bool {
    name.starts_with("babylon-")
}

/// Whether a line gives a dependency the package name of a `babylon-*` crate:
/// `package = "babylon-x"`, alone or inside an inline table.
fn renames_to_babylon(line: &str) -> bool {
    line.match_indices("package").any(|(at, _)| {
        let after = line[at + "package".len()..].trim_start();
        after
            .strip_prefix('=')
            .map(|value| value.trim_start().trim_start_matches(['"', '\'']))
            .is_some_and(is_babylon)
    })
}

#[test]
fn manifest_names_no_babylon_dependency() {
    let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let manifest =
        fs::read_to_string(&manifest_path).expect("the crate's own manifest is readable");
    let found = babylon_dependency_lines(&manifest);
    assert!(
        found.is_empty(),
        "babylon-interface must not depend on a babylon crate: {found:?}"
    );
}

#[test]
fn a_plain_entry_is_caught() {
    let manifest = "[dependencies]\nbevy = \"0.20\"\nbabylon-kernel = { path = \"../k\" }\n";
    assert_eq!(babylon_dependency_lines(manifest).len(), 1);
}

#[test]
fn a_table_header_form_is_caught_in_every_kind_of_table() {
    for header in [
        "[dependencies.babylon-kernel]",
        "[dev-dependencies.babylon-kernel]",
        "[build-dependencies.babylon-kernel]",
        "[target.'cfg(unix)'.dependencies.babylon-kernel]",
        "[target.x86_64-unknown-linux-gnu.dev-dependencies.babylon-kernel]",
    ] {
        let manifest = format!("{header}\npath = \"../k\"\n");
        assert_eq!(
            babylon_dependency_lines(&manifest).len(),
            1,
            "not caught: {header}"
        );
    }
}

#[test]
fn a_renamed_dependency_is_caught() {
    let inline = "[dependencies]\nkernel = { package = \"babylon-kernel\", path = \"../k\" }\n";
    assert_eq!(babylon_dependency_lines(inline).len(), 1);
    let table = "[dependencies.kernel]\npackage = \"babylon-kernel\"\npath = \"../k\"\n";
    assert_eq!(babylon_dependency_lines(table).len(), 1);
}

#[test]
fn a_manifest_with_bevy_only_and_a_babylon_package_name_passes() {
    let manifest = "[package]\nname = \"babylon-interface\"\n\n[dependencies]\nbevy = { workspace = true }\n\n[dev-dependencies.bevy]\nworkspace = true\n";
    assert_eq!(babylon_dependency_lines(manifest), Vec::<String>::new());
}
