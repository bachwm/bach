#![expect(
    clippy::unwrap_used,
    reason = "a failure in a helper of this test fails the test"
)]

use std::fs;
use std::path::Path;
use xtask::{read_workspace, workspace_root};

fn read(manifest: &Path) -> toml::Table {
    fs::read_to_string(manifest).unwrap().parse().unwrap()
}

#[test]
fn every_crate_of_bach_takes_the_licence_of_the_workspace() {
    let root = workspace_root();
    let workspace = read(&root.join("Cargo.toml"));
    assert_eq!(
        workspace["workspace"]["package"]["license"].as_str(),
        Some("GPL-3.0-or-later")
    );
    let vendored = root.join("vendor").canonicalize().unwrap();
    let members = read_workspace(&root.join("Cargo.toml")).unwrap().members;
    assert!(members.contains_key("bach-core"), "{members:?}");
    let without: Vec<_> = members
        .iter()
        .filter(|(_, folder)| !folder.starts_with(&vendored))
        .filter(|(_, folder)| {
            read(&folder.join("Cargo.toml"))["package"]
                .get("license")
                .and_then(|license| license.get("workspace"))
                .and_then(toml::Value::as_bool)
                != Some(true)
        })
        .collect();
    assert!(without.is_empty(), "{without:?}");
}

#[test]
fn every_library_that_bach_builds_in_brings_its_licence() {
    let written = xtask::source::notices(&workspace_root().canonicalize().unwrap()).unwrap();
    for whose in [
        "smithay ",
        "libseat ",
        "the font Heebo",
        "2024 Isaac Freund",
    ] {
        assert!(written.contains(whose), "{whose}");
    }
}
