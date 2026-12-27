#![expect(
    clippy::unwrap_used,
    reason = "a failure in a helper of this test fails the test"
)]

use std::collections::BTreeSet;
use std::fs;
use std::process::Command;
use xtask::source::PROGRAMS;
use xtask::workspace_root;

fn in_packaging(name: &str) -> String {
    fs::read_to_string(workspace_root().join("packaging").join(name)).unwrap()
}

fn told<'a>(recipe: &'a str, name: &str) -> &'a str {
    let begins = format!("\n{name}=");
    let (_, rest) = recipe.split_once(&begins).unwrap();
    rest.lines().next().unwrap()
}

#[test]
fn the_recipe_builds_the_version_and_the_crates_whose_licences_are_collected() {
    let recipe = in_packaging("arch/PKGBUILD");
    assert_eq!(told(&recipe, "pkgver"), env!("CARGO_PKG_VERSION"));
    let script = in_packaging("install.sh");
    let crates = told(&script, "crates").trim_matches(['(', ')']);
    assert_eq!(
        crates.split(' ').collect::<BTreeSet<_>>(),
        BTreeSet::from(PROGRAMS)
    );
}

#[test]
fn the_desktop_fits_the_system_that_it_is_installed_on() {
    let agent = "polkit-mate-authentication-agent-1";
    for (system, folder) in [
        ("arch", "/usr/lib/mate-polkit"),
        ("debian", "/usr/libexec"),
        ("fedora", "/usr/libexec"),
    ] {
        let name = format!("bach-installs-{}-{system}", std::process::id());
        let to = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&to);
        let done = Command::new(workspace_root().join("packaging/install.sh"))
            .arg("--into")
            .arg(&to)
            .args([system, "bach-desktop"])
            .status()
            .unwrap();
        assert!(done.success(), "{system}");
        let settings = fs::read_to_string(to.join("etc/xdg/bach/wm.kdl")).unwrap();
        let starts = format!("\nautostart \"{folder}/{agent}\"\n");
        assert!(settings.contains(&starts), "{system}");
        for service in ["waybar", "mako"] {
            let path = format!("usr/lib/systemd/user/{service}.service.d/bach.conf");
            let condition = fs::read_to_string(to.join(path)).ok();
            let only_elsewhere = "[Unit]\nConditionEnvironment=!XDG_CURRENT_DESKTOP=Bach\n";
            let wanted = (system == "debian").then_some(only_elsewhere);
            assert_eq!(condition.as_deref(), wanted, "{system}: {service}");
        }
        fs::remove_dir_all(to).unwrap();
    }
}

#[test]
fn the_changelog_says_something_of_this_version() {
    let changelog = fs::read_to_string(workspace_root().join("CHANGELOG.md")).unwrap();
    let heading = format!("\n## {}\n", env!("CARGO_PKG_VERSION"));
    let (_, rest) = changelog.split_once(&heading).unwrap();
    let section = rest.split("\n## ").next().unwrap();
    assert!(section.lines().any(|line| line.starts_with("- ")));
}
