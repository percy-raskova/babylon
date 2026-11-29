//! The interface crate depends on Bevy only: no `babylon-*` crate.

use std::fs;
use std::path::Path;

#[test]
fn manifest_names_no_babylon_dependency() {
    let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let manifest =
        fs::read_to_string(&manifest_path).expect("the crate's own manifest is readable");
    let mut in_dependency_table = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_dependency_table = line.contains("dependencies");
        } else if in_dependency_table {
            assert!(
                !line.starts_with("babylon-"),
                "babylon-interface must not depend on a babylon crate: {line}"
            );
        }
    }
}
