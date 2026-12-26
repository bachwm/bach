#![expect(
    clippy::unwrap_used,
    reason = "a failure in a helper of this test fails the test"
)]

use std::collections::BTreeSet;
use std::fs;
use xtask::source::PROGRAMS;
use xtask::workspace_root;

fn recipe() -> String {
    fs::read_to_string(workspace_root().join("packaging/arch/PKGBUILD")).unwrap()
}

fn told<'a>(recipe: &'a str, name: &str) -> &'a str {
    let begins = format!("\n{name}=");
    let (_, rest) = recipe.split_once(&begins).unwrap();
    rest.lines().next().unwrap()
}

#[test]
fn the_recipe_builds_the_version_and_the_crates_whose_licences_are_collected() {
    let recipe = recipe();
    assert_eq!(told(&recipe, "pkgver"), env!("CARGO_PKG_VERSION"));
    let crates = told(&recipe, "_crates").trim_matches(['(', ')']);
    assert_eq!(
        crates.split(' ').collect::<BTreeSet<_>>(),
        BTreeSet::from(PROGRAMS)
    );
}

#[test]
fn the_changelog_says_something_of_this_version() {
    let changelog = fs::read_to_string(workspace_root().join("CHANGELOG.md")).unwrap();
    let heading = format!("\n## {}\n", env!("CARGO_PKG_VERSION"));
    let (_, rest) = changelog.split_once(&heading).unwrap();
    let section = rest.split("\n## ").next().unwrap();
    assert!(section.lines().any(|line| line.starts_with("- ")));
}
