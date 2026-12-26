use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use xtask::{
    Allowed, Dependency, Violation, Workspace, check, load_policy, violations, workspace_root,
};

fn policy() -> PathBuf {
    workspace_root().join("architecture/dependencies.toml")
}

#[test]
fn real_workspace_respects_the_policy() {
    let found = check(&workspace_root().join("Cargo.toml"), &policy()).unwrap();
    assert_eq!(found, Vec::new());
}

#[test]
fn model_depending_on_smithay_is_rejected() {
    let manifest =
        workspace_root().join("xtask/tests/fixtures/forbidden-dependency/workspace/Cargo.toml");
    let found = check(&manifest, &policy()).unwrap();
    assert_eq!(
        found,
        vec![Violation::ForbiddenDependency {
            krate: "bach-model".to_string(),
            dependency: "smithay".to_string(),
        }]
    );
}

#[test]
fn same_name_crate_from_outside_the_workspace_is_rejected() {
    let manifest =
        workspace_root().join("xtask/tests/fixtures/impostor-dependency/workspace/Cargo.toml");
    let found = check(&manifest, &policy()).unwrap();
    assert_eq!(
        found,
        vec![Violation::NotTheWorkspaceCrate {
            krate: "bach-core".to_string(),
            dependency: "bach-model".to_string(),
        }]
    );
}

#[test]
fn internal_crate_missing_from_the_workspace_is_rejected() {
    let policy = BTreeMap::from([
        (
            "bach-core".to_string(),
            Allowed {
                everywhere: BTreeSet::from(["bach-model".to_string()]),
                in_tests: BTreeSet::new(),
            },
        ),
        ("bach-model".to_string(), Allowed::default()),
    ]);
    let workspace = Workspace {
        members: BTreeMap::from([("bach-core".to_string(), PathBuf::from("/w/bach-core"))]),
        dependencies: BTreeMap::from([(
            "bach-core".to_string(),
            BTreeSet::from([Dependency {
                name: "bach-model".to_string(),
                path: None,
                only_in_tests: false,
            }]),
        )]),
    };
    assert_eq!(
        violations(&policy, &workspace),
        vec![Violation::NotTheWorkspaceCrate {
            krate: "bach-core".to_string(),
            dependency: "bach-model".to_string(),
        }]
    );
}

#[test]
fn a_tool_may_use_the_compositor_only_in_its_tests() {
    let policy = load_policy(&policy()).unwrap();
    for tool in ["bach-wm", "bachctl"] {
        assert!(!policy[tool].everywhere.contains("bach-core"), "{tool}");
        assert!(!policy[tool].everywhere.contains("bach-model"), "{tool}");
    }
    let home = PathBuf::from("/w/bach-core");
    let uses = |only_in_tests| Workspace {
        members: BTreeMap::from([("bach-core".to_string(), home.clone())]),
        dependencies: BTreeMap::from([(
            "bach-wm".to_string(),
            BTreeSet::from([Dependency {
                name: "bach-core".to_string(),
                path: Some(home.clone()),
                only_in_tests,
            }]),
        )]),
    };
    assert_eq!(violations(&policy, &uses(true)), Vec::new());
    assert_eq!(
        violations(&policy, &uses(false)),
        vec![Violation::ForbiddenDependency {
            krate: "bach-wm".to_string(),
            dependency: "bach-core".to_string(),
        }]
    );
}
