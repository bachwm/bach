pub mod bar;
pub mod client;
pub mod delay;
pub mod greetd;
pub mod guarded;
pub mod guest;
pub mod locker;
pub mod logind;
pub mod long_run;
pub mod mover;
pub mod notices;
pub mod pinned;
pub mod plant;
pub mod plant_vm;
pub mod probe;
pub mod recorder;
pub mod satellite;
pub mod scene;
pub mod source;
pub mod stage;
pub mod vm;
pub mod wlcs;
pub mod wm;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Violation {
    UnlistedCrate { krate: String },
    ForbiddenDependency { krate: String, dependency: String },
    NotTheWorkspaceCrate { krate: String, dependency: String },
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Violation::UnlistedCrate { krate } => write!(
                f,
                "{krate} is not listed in the dependency policy; add it with its allowed dependencies"
            ),
            Violation::ForbiddenDependency { krate, dependency } => {
                write!(f, "{krate} may not depend on {dependency}")
            }
            Violation::NotTheWorkspaceCrate { krate, dependency } => write!(
                f,
                "{krate} depends on a {dependency} that is not this workspace's {dependency} crate"
            ),
        }
    }
}

#[derive(Debug, Default)]
pub struct Allowed {
    pub everywhere: BTreeSet<String>,
    pub in_tests: BTreeSet<String>,
}

pub type Policy = BTreeMap<String, Allowed>;

pub fn workspace_root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent()
        .map_or_else(|| here.to_path_buf(), Path::to_path_buf)
}

pub fn load_policy(path: &Path) -> Result<Policy, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let table: toml::Table =
        toml::from_str(&text).map_err(|e| format!("cannot parse {}: {e}", path.display()))?;
    let crates = table
        .get("crates")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| format!("{} has no [crates] table", path.display()))?;
    let mut policy = Policy::new();
    for (name, entry) in crates {
        let allowed = Allowed {
            everywhere: listed(name, entry, "allow")?
                .ok_or_else(|| format!("crates.{name} has no allow list"))?,
            in_tests: listed(name, entry, "allow-in-tests")?.unwrap_or_default(),
        };
        policy.insert(name.clone(), allowed);
    }
    Ok(policy)
}

fn listed(krate: &str, entry: &toml::Value, key: &str) -> Result<Option<BTreeSet<String>>, String> {
    let Some(list) = entry.get(key) else {
        return Ok(None);
    };
    list.as_array()
        .ok_or_else(|| format!("crates.{krate}.{key} is not a list"))?
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("crates.{krate}.{key} holds a non-string entry"))
        })
        .collect::<Result<_, _>>()
        .map(Some)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Dependency {
    pub name: String,
    pub path: Option<PathBuf>,
    pub only_in_tests: bool,
}

#[derive(Debug, Default)]
pub struct Workspace {
    pub members: BTreeMap<String, PathBuf>,
    pub dependencies: BTreeMap<String, BTreeSet<Dependency>>,
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

pub fn read_workspace(manifest: &Path) -> Result<Workspace, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(cargo)
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .arg("--manifest-path")
        .arg(manifest)
        .output()
        .map_err(|e| format!("cannot run cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed for {}: {}",
            manifest.display(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("cannot parse cargo metadata output: {e}"))?;
    let packages = metadata
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or("cargo metadata output has no packages")?;
    let mut workspace = Workspace::default();
    for package in packages {
        let name = package
            .get("name")
            .and_then(serde_json::Value::as_str)
            .ok_or("a package has no name")?;
        let manifest_path = package
            .get("manifest_path")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("{name} has no manifest path"))?;
        let dir = Path::new(manifest_path)
            .parent()
            .ok_or_else(|| format!("{name} has a manifest path without a folder"))?;
        workspace.members.insert(name.to_string(), canonical(dir));
        let deps = package
            .get("dependencies")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| format!("{name} has no dependency list"))?;
        let mut found = BTreeSet::new();
        for dep in deps {
            let dep_name = dep
                .get("name")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| format!("{name} has a dependency without a name"))?;
            let path = dep
                .get("path")
                .and_then(serde_json::Value::as_str)
                .map(|p| canonical(Path::new(p)));
            found.insert(Dependency {
                name: dep_name.to_string(),
                path,
                only_in_tests: dep.get("kind").and_then(serde_json::Value::as_str) == Some("dev"),
            });
        }
        workspace.dependencies.insert(name.to_string(), found);
    }
    Ok(workspace)
}

pub fn violations(policy: &Policy, workspace: &Workspace) -> Vec<Violation> {
    let mut out = BTreeSet::new();
    for (krate, deps) in &workspace.dependencies {
        let Some(allowed) = policy.get(krate) else {
            out.insert(Violation::UnlistedCrate {
                krate: krate.clone(),
            });
            continue;
        };
        for dep in deps {
            let fits = allowed.everywhere.contains(&dep.name)
                || (dep.only_in_tests && allowed.in_tests.contains(&dep.name));
            if !fits {
                out.insert(Violation::ForbiddenDependency {
                    krate: krate.clone(),
                    dependency: dep.name.clone(),
                });
            } else if policy.contains_key(&dep.name)
                && workspace
                    .members
                    .get(&dep.name)
                    .is_none_or(|expected| dep.path.as_ref() != Some(expected))
            {
                out.insert(Violation::NotTheWorkspaceCrate {
                    krate: krate.clone(),
                    dependency: dep.name.clone(),
                });
            }
        }
    }
    out.into_iter().collect()
}

pub fn check(manifest: &Path, policy_path: &Path) -> Result<Vec<Violation>, String> {
    let policy = load_policy(policy_path)?;
    let workspace = read_workspace(manifest)?;
    Ok(violations(&policy, &workspace))
}
