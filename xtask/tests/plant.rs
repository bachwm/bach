use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use xtask::plant::{
    apart_from_the_sources, claim, contained, copy_sources, fresh_copy, load, planted, test_fails,
};
use xtask::workspace_root;

const FOLDERS: [&str; 9] = [
    ".cargo",
    "crates/bach-model/src",
    "xtask",
    "vm",
    "vendor",
    "examples",
    "share",
    "docs",
    ".github",
];

static CHILDREN_INHERIT_OPEN_FILES: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    CHILDREN_INHERIT_OPEN_FILES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn scratch(name: &str) -> std::io::Result<PathBuf> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
fn every_planted_bug_still_fits_the_source() {
    let root = workspace_root();
    let bugs = load(&root).unwrap();
    assert!(!bugs.is_empty());
    for bug in &bugs {
        planted(&root, bug).unwrap();
    }
}

#[test]
fn a_file_that_leads_out_of_the_copy_is_refused() {
    let dir = scratch("plant-contained").unwrap();
    let copy = dir.join("workspace");
    let model = copy.join("crates/bach-model/src");
    std::fs::create_dir_all(&model).unwrap();
    std::fs::write(model.join("model.rs"), "inside").unwrap();
    std::fs::write(dir.join("real.rs"), "outside").unwrap();
    std::os::unix::fs::symlink(dir.join("real.rs"), model.join("link.rs")).unwrap();

    let inside = contained(&copy, "crates/bach-model/src/model.rs").unwrap();
    assert_eq!(std::fs::read_to_string(inside).unwrap(), "inside");
    let through_a_link = contained(&copy, "crates/bach-model/src/link.rs");
    assert!(through_a_link.is_err_and(|e| e.contains("leads outside")));
    let upwards = contained(&copy, "crates/bach-model/src/../../../../real.rs");
    assert!(upwards.is_err_and(|e| e.contains("leads outside")));
    assert!(contained(&copy, "crates/bach-model/src/missing.rs").is_err());
}

#[test]
fn a_second_run_in_the_same_folder_is_refused_until_the_first_ends() {
    let _alone = alone();
    let work = scratch("plant-claim").unwrap();
    let first = claim(&work).unwrap();
    let second = claim(&work);
    assert!(second.is_err_and(|e| e.contains("another plant-bugs run")));
    drop(first);
    assert!(claim(&work).is_ok());
}

#[test]
fn a_test_program_that_never_ends_is_stopped_and_is_not_a_verdict() {
    let _alone = alone();
    let logs = scratch("plant-time-limit").unwrap();
    let started = Instant::now();
    let mut endless = Command::new("sleep");
    endless.arg("600");
    let stopped = test_fails(&mut endless, &logs, Duration::from_millis(200));
    assert!(stopped.is_err_and(|e| e.contains("ran longer than")));
    assert!(started.elapsed() < Duration::from_secs(60));
}

#[test]
fn a_program_that_ends_without_a_test_result_is_not_a_verdict() {
    let _alone = alone();
    let logs = scratch("plant-no-result").unwrap();
    let mut silent = Command::new("true");
    assert!(test_fails(&mut silent, &logs, Duration::from_secs(60)).is_err());
    let mut missing = Command::new(logs.join("no-such-program"));
    let unstarted = test_fails(&mut missing, &logs, Duration::from_secs(60));
    assert!(unstarted.is_err_and(|e| e.contains("cannot start")));
}

#[test]
fn a_program_that_reports_its_tests_gives_a_verdict() {
    let _alone = alone();
    let logs = scratch("plant-result").unwrap();
    let report = |line: &str, code: &str| {
        let mut shell = Command::new("sh");
        shell.args(["-c", &format!("echo '{line}'; exit {code}")]);
        shell
    };
    let limit = Duration::from_secs(60);
    let passing = test_fails(&mut report("test result: ok. 1 passed", "0"), &logs, limit);
    assert_eq!(passing, Ok(false));
    let failing = test_fails(
        &mut report("test result: FAILED. 1 failed", "101"),
        &logs,
        limit,
    );
    assert_eq!(failing, Ok(true));
    let odd = test_fails(
        &mut report("test result: FAILED. 1 failed", "3"),
        &logs,
        limit,
    );
    assert!(odd.is_err());
}

#[test]
fn a_build_folder_that_really_lies_inside_the_copied_sources_is_refused() {
    let root = scratch("plant-apart").unwrap();
    std::fs::create_dir_all(root.join("crates/bach-model/build")).unwrap();
    std::fs::create_dir_all(root.join("xtask")).unwrap();
    std::fs::create_dir_all(root.join("target")).unwrap();
    std::fs::create_dir_all(root.join("crates-build")).unwrap();
    std::os::unix::fs::symlink(
        root.join("crates/bach-model/build"),
        root.join("build-link"),
    )
    .unwrap();

    for outside in [
        "target/planted-bugs",
        "crates-build/planted-bugs",
        "new/planted-bugs",
    ] {
        assert_eq!(
            apart_from_the_sources(&root, &root.join(outside)),
            Ok(()),
            "{outside}"
        );
    }
    for inside in [
        "crates/bach-model/build/planted-bugs",
        "xtask/out/planted-bugs",
        "build-link/planted-bugs",
        "target/../crates/bach-model/build/planted-bugs",
        "missing/../crates/planted-bugs",
    ] {
        let refused = apart_from_the_sources(&root, &root.join(inside));
        assert!(refused.is_err(), "{inside}");
    }
}

#[test]
fn a_link_to_a_folder_inside_the_sources_is_not_followed() {
    let dir = scratch("plant-linked-folder").unwrap();
    let root = dir.join("checkout");
    let build = dir.join("build");
    for folder in FOLDERS {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    for file in [
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "clippy.toml",
    ] {
        std::fs::write(root.join(file), "").unwrap();
    }
    std::fs::write(root.join("crates/bach-model/src/model.rs"), "model").unwrap();
    let work = build.join("planted-bugs");
    let copy = work.join("workspace");
    std::fs::create_dir_all(&copy).unwrap();
    assert_eq!(apart_from_the_sources(&root, &work), Ok(()));
    assert_eq!(copy_sources(&root, &copy), Ok(()));
    let copied = std::fs::read_to_string(copy.join("crates/bach-model/src/model.rs"));
    assert_eq!(copied.unwrap(), "model");

    std::os::unix::fs::symlink(&build, root.join("crates/cache-link")).unwrap();
    assert_eq!(apart_from_the_sources(&root, &work), Ok(()));
    let refused = copy_sources(&root, &copy);
    assert!(refused.is_err_and(|e| e.contains("link to a folder")));
    assert!(!copy.join("crates/cache-link").exists());
}

#[test]
fn a_checkout_that_lies_inside_the_folder_the_tool_empties_is_refused_and_left_alone() {
    let build = scratch("plant-inside-out").unwrap();
    let work = build.join("planted-bugs");
    std::fs::create_dir_all(build.join("elsewhere")).unwrap();
    std::os::unix::fs::symlink(build.join("elsewhere"), build.join("linked")).unwrap();

    for (checkout, work) in [
        ("planted-bugs/workspace", work.clone()),
        ("planted-bugs/workspace/deeper/checkout", work.clone()),
        (
            "elsewhere/planted-bugs/workspace/checkout",
            build.join("linked/planted-bugs"),
        ),
    ] {
        let root = build.join(checkout);
        let model = root.join("crates/bach-model/src/model.rs");
        std::fs::create_dir_all(root.join("crates/bach-model/src")).unwrap();
        std::fs::write(root.join("Cargo.toml"), "the real manifest").unwrap();
        std::fs::write(&model, "the real model").unwrap();

        let refused = fresh_copy(&root, &work);
        assert!(
            refused.is_err_and(|e| e.contains("lie inside it")),
            "{checkout}"
        );
        assert_eq!(
            std::fs::read_to_string(&model).unwrap(),
            "the real model",
            "{checkout}"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("Cargo.toml")).unwrap(),
            "the real manifest",
            "{checkout}"
        );
        assert!(!work.join("lock").exists(), "{checkout}");
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[test]
fn sources_linked_into_the_folder_the_tool_empties_are_refused_and_left_alone() {
    let dir = scratch("plant-linked-sources").unwrap();
    let root = dir.join("checkout");
    let work = dir.join("build/planted-bugs");
    let real = work.join("workspace/crates");
    std::fs::create_dir_all(real.join("bach-model/src")).unwrap();
    std::fs::write(real.join("bach-model/src/model.rs"), "the real model").unwrap();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("Cargo.toml"), "the real manifest").unwrap();
    std::os::unix::fs::symlink(&real, root.join("crates")).unwrap();

    let refused = fresh_copy(&root, &work);
    assert!(refused.is_err_and(|e| e.contains("lie inside it")));
    assert_eq!(
        std::fs::read_to_string(real.join("bach-model/src/model.rs")).unwrap(),
        "the real model"
    );
}

#[test]
fn a_fresh_copy_replaces_what_an_earlier_run_left() {
    let _alone = alone();
    let dir = scratch("plant-fresh").unwrap();
    let root = dir.join("checkout");
    let work = dir.join("build/planted-bugs");
    for folder in FOLDERS {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    for file in [
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "clippy.toml",
    ] {
        std::fs::write(root.join(file), "").unwrap();
    }
    std::fs::write(root.join("crates/bach-model/src/model.rs"), "new").unwrap();
    std::fs::create_dir_all(work.join("workspace/crates")).unwrap();
    std::fs::write(work.join("workspace/crates/left-over.rs"), "old").unwrap();

    let (_claimed, copy) = fresh_copy(&root, &work).unwrap();
    assert_eq!(copy, work.join("workspace"));
    assert!(!copy.join("crates/left-over.rs").exists());
    assert_eq!(
        std::fs::read_to_string(copy.join("crates/bach-model/src/model.rs")).unwrap(),
        "new"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("crates/bach-model/src/model.rs")).unwrap(),
        "new"
    );
}

#[test]
fn a_source_file_linked_into_the_folder_the_tool_empties_is_refused_and_left_alone() {
    let _alone = alone();
    let dir = scratch("plant-linked-file").unwrap();
    let root = dir.join("checkout");
    let work = dir.join("build/planted-bugs");
    let real = work.join("workspace/kept/model.rs");
    std::fs::create_dir_all(work.join("workspace/kept")).unwrap();
    std::fs::write(&real, "the real model").unwrap();
    for folder in FOLDERS {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    for file in [
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "clippy.toml",
    ] {
        std::fs::write(root.join(file), "").unwrap();
    }
    std::os::unix::fs::symlink(&real, root.join("crates/bach-model/src/model.rs")).unwrap();

    let refused = fresh_copy(&root, &work);
    assert!(refused.is_err_and(|e| e.contains("lie inside it")));
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "the real model");
    assert_eq!(
        std::fs::read_to_string(root.join("crates/bach-model/src/model.rs")).unwrap(),
        "the real model"
    );
    assert!(!work.join("lock").exists());

    std::fs::remove_file(root.join("crates/bach-model/src/model.rs")).unwrap();
    std::fs::write(dir.join("elsewhere.rs"), "linked from outside").unwrap();
    std::os::unix::fs::symlink(
        dir.join("elsewhere.rs"),
        root.join("crates/bach-model/src/model.rs"),
    )
    .unwrap();
    let (_claimed, copy) = fresh_copy(&root, &work).unwrap();
    assert_eq!(
        std::fs::read_to_string(copy.join("crates/bach-model/src/model.rs")).unwrap(),
        "linked from outside"
    );
    assert!(!real.exists());
}

fn sources(dir: &Path, into: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            if !path.ends_with("target") {
                sources(&path, into)?;
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
    Ok(())
}

fn included(text: &str) -> Vec<Result<String, String>> {
    let mut names = Vec::new();
    for word in ["include!(", "include_str!(", "include_bytes!("] {
        for rest in text.split(word).skip(1) {
            let argument = rest.trim_start();
            let raw = argument.strip_prefix('r').unwrap_or(argument);
            let hashes = raw.len() - raw.trim_start_matches('#').len();
            let end = format!("\"{}", "#".repeat(hashes));
            let name = raw[hashes..]
                .strip_prefix('"')
                .and_then(|literal| literal.split_once(end.as_str()))
                .map(|(name, _)| name.to_string());
            names.push(name.ok_or_else(|| argument.chars().take(40).collect()));
        }
    }
    names
}

#[test]
fn an_included_file_is_read_from_a_plain_or_a_raw_name_and_nothing_else_is_guessed() {
    let text = r###"
        include_str!("../a.md");
        include_str!(
            r"../b.md"
        );
        include_bytes!(r#"../c.md"#);
        include!(concat!("d", ".rs"));
    "###;
    let names = included(text);
    let read: Vec<&str> = names.iter().flatten().map(String::as_str).collect();
    assert_eq!(read, ["../a.md", "../b.md", "../c.md"]);
    assert_eq!(names.iter().filter(|name| name.is_err()).count(), 1);
}

#[test]
fn every_file_the_sources_include_is_in_the_copy() {
    let root = workspace_root().canonicalize().unwrap();
    let copy = scratch("plant-included").unwrap();
    assert_eq!(copy_sources(&root, &copy), Ok(()));
    let mut files = Vec::new();
    for folder in ["crates", "xtask/src"] {
        sources(&root.join(folder), &mut files).unwrap();
    }
    let mut found = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for name in included(&text) {
            let shown = file.display();
            let name = name.unwrap_or_else(|text| {
                panic!("{shown} includes a file this test cannot name: {text}")
            });
            let path = file.parent().unwrap().join(&name);
            let path = path
                .canonicalize()
                .unwrap_or_else(|e| panic!("{shown} includes {name}: {e}"));
            let inside = path.strip_prefix(&root).unwrap().to_path_buf();
            assert!(
                copy.join(&inside).is_file(),
                "{shown} includes {name}, which the copy lacks"
            );
            found.push(inside);
        }
    }
    assert!(found.contains(&PathBuf::from("examples/bach-monitors.py")));
}
