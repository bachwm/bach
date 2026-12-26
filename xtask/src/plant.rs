use std::fmt;
use std::fs::File;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub const LIST: &str = "crates/bach-test/planted-bugs.toml";
pub const MODEL: &str = "crates/bach-model";
const SEED: &str = "8";
const RANDOM: &str = "random";
const TEST_FAILED: i32 = 101;
const TIME_LIMIT: Duration = Duration::from_secs(600);
const POLL: Duration = Duration::from_millis(20);
const COPY: &str = "workspace";
const COPIED: [&str; 13] = [
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "clippy.toml",
    ".cargo",
    "crates",
    "xtask",
    "vm",
    "vendor",
    "examples",
    "share",
    "docs",
    ".github",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suite {
    Random,
    Scenarios,
}

impl fmt::Display for Suite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Suite::Random => "random",
            Suite::Scenarios => "scenarios",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bug {
    pub name: String,
    pub file: String,
    pub find: String,
    pub replace: String,
    pub caught_by: Suite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Caught(Suite),
    Missed,
    DoesNotCompile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Test {
    pub name: String,
    pub executable: PathBuf,
    pub folder: PathBuf,
}

pub fn parse(text: &str) -> Result<Vec<Bug>, String> {
    let table: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
    let entries = table
        .get("bug")
        .and_then(toml::Value::as_array)
        .ok_or("no [[bug]] entries")?;
    let mut bugs: Vec<Bug> = Vec::new();
    for entry in entries {
        let field = |key: &str| {
            entry
                .get(key)
                .and_then(toml::Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| format!("a [[bug]] entry has no {key} string"))
        };
        let name = field("name")?;
        let caught_by = match field("caught_by")?.as_str() {
            "random" => Suite::Random,
            "scenarios" => Suite::Scenarios,
            other => {
                return Err(format!(
                    "{name}: caught_by is {other}, not random or scenarios"
                ));
            }
        };
        if bugs.iter().any(|b| b.name == name) {
            return Err(format!("two bugs are named {name}"));
        }
        let file = field("file")?;
        let path = Path::new(&file);
        let plain = path.components().all(|c| matches!(c, Component::Normal(_)));
        if !plain || !path.starts_with(MODEL) {
            return Err(format!("{name}: {file} is not a plain path inside {MODEL}"));
        }
        bugs.push(Bug {
            file,
            find: field("find")?,
            replace: field("replace")?,
            name,
            caught_by,
        });
    }
    Ok(bugs)
}

pub fn load(root: &Path) -> Result<Vec<Bug>, String> {
    let path = root.join(LIST);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn plant(source: &str, bug: &Bug) -> Result<String, String> {
    swap(source, &bug.name, &bug.file, &bug.find, &bug.replace)
}

pub fn swap(
    source: &str,
    name: &str,
    file: &str,
    find: &str,
    replace: &str,
) -> Result<String, String> {
    let places = source.matches(find).count();
    if places != 1 {
        return Err(format!(
            "{name}: its text is found {places} times in {file}, not once"
        ));
    }
    if find == replace {
        return Err(format!("{name}: it changes nothing"));
    }
    Ok(source.replacen(find, replace, 1))
}

pub fn planted(root: &Path, bug: &Bug) -> Result<String, String> {
    let path = root.join(&bug.file);
    let source = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    plant(&source, bug)
}

pub fn contained(copy: &Path, file: &str) -> Result<PathBuf, String> {
    let real = |path: &Path| {
        path.canonicalize()
            .map_err(|e| format!("cannot find {}: {e}", path.display()))
    };
    let path = real(&copy.join(file))?;
    if !path.starts_with(real(copy)?) {
        return Err(format!("{file} leads outside {}", copy.display()));
    }
    Ok(path)
}

pub fn apart_from_the_sources(root: &Path, work: &Path) -> Result<(), String> {
    let copy = resolved(&work.join(COPY))?;
    let work = resolved(work)?;
    let checkout = root
        .canonicalize()
        .map_err(|e| format!("cannot find {}: {e}", root.display()))?;
    if checkout.starts_with(&copy) {
        return Err(replaces(&copy, &checkout));
    }
    for entry in COPIED {
        let Ok(source) = root.join(entry).canonicalize() else {
            continue;
        };
        if source.starts_with(&copy) {
            return Err(replaces(&copy, &source));
        }
        if work.starts_with(&source) {
            return Err(format!(
                "the build folder puts {} inside {}, which is copied; choose a build folder outside the sources",
                work.display(),
                source.display()
            ));
        }
    }
    Ok(())
}

fn replaces(copy: &Path, source: &Path) -> String {
    format!(
        "the tool empties {} before every run, and the sources at {} lie inside it; choose another build folder",
        copy.display(),
        source.display()
    )
}

pub fn fresh_copy(root: &Path, work: &Path) -> Result<(File, PathBuf), String> {
    apart_from_the_sources(root, work)?;
    let copy = work.join(COPY);
    let files = listed(root, &copy)?;
    let claimed = claim(work)?;
    if copy.exists() {
        std::fs::remove_dir_all(&copy)
            .map_err(|e| format!("cannot remove {}: {e}", copy.display()))?;
    }
    copy_files(&files)?;
    Ok((claimed, copy))
}

fn resolved(path: &Path) -> Result<PathBuf, String> {
    let mut existing = path;
    let mut rest = Vec::new();
    loop {
        if let Ok(real) = existing.canonicalize() {
            return Ok(rest.iter().rev().fold(real, |path, name| path.join(name)));
        }
        let (Some(parent), Some(name)) = (existing.parent(), existing.file_name()) else {
            return Err(format!(
                "cannot tell where the build folder {} really is",
                path.display()
            ));
        };
        rest.push(name);
        existing = parent;
    }
}

pub fn test_fails(program: &mut Command, logs: &Path, limit: Duration) -> Result<bool, String> {
    std::fs::create_dir_all(logs).map_err(|e| format!("cannot create {}: {e}", logs.display()))?;
    let said = logs.join("stdout");
    let complained = logs.join("stderr");
    let create = |path: &Path| {
        File::create(path).map_err(|e| format!("cannot create {}: {e}", path.display()))
    };
    let read = |path: &Path| {
        std::fs::read(path)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .map_err(|e| format!("cannot read {}: {e}", path.display()))
    };
    let mut child = program
        .stdout(create(&said)?)
        .stderr(create(&complained)?)
        .spawn()
        .map_err(|e| format!("cannot start {program:?}: {e}"))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < limit => std::thread::sleep(POLL),
            Ok(None) => {
                let stopped = child.kill().and_then(|()| child.wait());
                return Err(format!(
                    "it ran longer than {} s and was stopped ({stopped:?})\n{}",
                    limit.as_secs(),
                    last_lines(&read(&complained)?)
                ));
            }
            Err(e) => return Err(format!("cannot wait for {program:?}: {e}")),
        }
    };
    match failed(status.code(), &read(&said)?) {
        Ok(fails) => Ok(fails),
        Err(e) => Err(format!("{e}\n{}", last_lines(&read(&complained)?))),
    }
}

pub fn claim(work: &Path) -> Result<File, String> {
    std::fs::create_dir_all(work).map_err(|e| format!("cannot create {}: {e}", work.display()))?;
    let path = work.join("lock");
    let lock = File::create(&path).map_err(|e| format!("cannot create {}: {e}", path.display()))?;
    lock.try_lock().map_err(|e| {
        format!(
            "another plant-bugs run seems to be using {}: {e}",
            work.display()
        )
    })?;
    Ok(lock)
}

pub fn built(success: bool, messages: &str) -> Result<Option<Vec<Test>>, String> {
    let mut tests = Vec::new();
    let mut compile_error = false;
    for line in messages.lines() {
        let Ok(message) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let text = |path: &[&str]| {
            path.iter()
                .try_fold(&message, |value, key| value.get(key))
                .and_then(serde_json::Value::as_str)
        };
        match text(&["reason"]) {
            Some("compiler-message") => {
                compile_error |= text(&["message", "level"]) == Some("error");
            }
            Some("compiler-artifact") => {
                let is_test = message
                    .get("profile")
                    .and_then(|p| p.get("test"))
                    .and_then(serde_json::Value::as_bool)
                    == Some(true);
                let folder = text(&["manifest_path"]).and_then(|m| Path::new(m).parent());
                if let (true, Some(name), Some(executable), Some(folder)) = (
                    is_test,
                    text(&["target", "name"]),
                    text(&["executable"]),
                    folder,
                ) {
                    tests.push(Test {
                        name: name.to_string(),
                        executable: PathBuf::from(executable),
                        folder: folder.to_path_buf(),
                    });
                }
            }
            _ => {}
        }
    }
    match (success, compile_error) {
        (false, true) => Ok(None),
        (false, false) => {
            Err("cargo could not build the tests, and not because the code is wrong".to_string())
        }
        (true, _)
            if tests.iter().any(|t| t.name == RANDOM) && tests.iter().any(|t| t.name != RANDOM) =>
        {
            Ok(Some(tests))
        }
        (true, _) => Err(format!(
            "cargo did not build both the random test and the others: {tests:?}"
        )),
    }
}

pub fn failed(code: Option<i32>, output: &str) -> Result<bool, String> {
    let said = |result: &str| output.lines().any(|l| l.starts_with(result));
    match code {
        Some(0) if said("test result: ok") => Ok(false),
        Some(TEST_FAILED) if said("test result: FAILED") => Ok(true),
        _ => Err(format!(
            "it ended with {code:?} and without a test result, so this is not a verdict"
        )),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Caught(String),
    NotNoticed(String),
    None(String),
}

pub fn judge(bug: &Bug, verdict: Result<Verdict, String>) -> Answer {
    let of_it = |why: &str| format!("{}: {why}", bug.name);
    match (verdict, bug.caught_by) {
        (Ok(Verdict::Caught(Suite::Scenarios)), Suite::Random) => Answer::NotNoticed(of_it(
            "the random test no longer catches it, only the scenarios do",
        )),
        (Ok(Verdict::Caught(suite)), _) => Answer::Caught(format!("caught by {suite}")),
        (Ok(Verdict::Missed), _) => Answer::NotNoticed(of_it("no test catches it")),
        (Ok(Verdict::DoesNotCompile), _) => Answer::None(of_it("it does not compile")),
        (Err(problem), _) => Answer::None(of_it(&problem)),
    }
}

pub fn run(root: &Path, only: &[String]) -> Result<(), String> {
    let bugs = load(root)?;
    for name in only {
        if !bugs.iter().any(|b| &b.name == name) {
            return Err(format!("no planted bug is named {name}"));
        }
    }
    for bug in &bugs {
        planted(root, bug)?;
    }
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| "target".into(), PathBuf::from);
    let work = root.join(target).join("planted-bugs");
    let (_claimed, copy) = fresh_copy(root, &work)?;
    if verdict(&work, Suite::Random)? != Verdict::Missed {
        return Err("the tests fail before any bug is planted".to_string());
    }
    let chosen = bugs
        .iter()
        .filter(|b| only.is_empty() || only.contains(&b.name));
    one_after_the_other(chosen.map(|bug| (bug.name.as_str(), bug)), |bug| {
        let path = contained(&copy, &bug.file)?;
        let original = std::fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        write(&path, &plant(&original, bug)?)?;
        let verdict = verdict(&work, bug.caught_by);
        write(&path, &original)?;
        Ok(judge(bug, verdict))
    })
}

pub fn one_after_the_other<'a, B>(
    bugs: impl Iterator<Item = (&'a str, B)>,
    mut ask: impl FnMut(B) -> Result<Answer, String>,
) -> Result<(), String> {
    let mut unnoticed = Vec::new();
    let mut unknown = Vec::new();
    for (name, bug) in bugs {
        match ask(bug) {
            Ok(Answer::Caught(how)) => println!("{how}: {name}"),
            Ok(Answer::NotNoticed(why)) => {
                println!("NOT NOTICED: {name}");
                unnoticed.push(why);
            }
            Ok(Answer::None(why)) => {
                println!("NO ANSWER: {name}");
                unknown.push(why);
            }
            Err(why) => {
                let stopped = format!("stopped at {name}, the rest was not tried: {why}");
                let before = told(&unnoticed, &unknown).err();
                let said: Vec<String> = [stopped].into_iter().chain(before).collect();
                return Err(said.join("\n\n"));
            }
        }
    }
    told(&unnoticed, &unknown)?;
    println!("every planted bug is caught the way the list says");
    Ok(())
}

fn told(unnoticed: &[String], unknown: &[String]) -> Result<(), String> {
    let mut said = Vec::new();
    if !unnoticed.is_empty() {
        said.push(format!(
            "{} not noticed as the list says: a test lost its teeth, or what they break is gone\n{}",
            unnoticed.len(),
            unnoticed.join("\n")
        ));
    }
    if !unknown.is_empty() {
        said.push(format!(
            "{} without an answer: their run ended in another way, which says nothing about the tests\n{}",
            unknown.len(),
            unknown.join("\n")
        ));
    }
    match said.is_empty() {
        true => Ok(()),
        false => Err(said.join("\n\n")),
    }
}

pub fn order(caught_by: Suite) -> [Suite; 2] {
    match caught_by {
        Suite::Random => [Suite::Random, Suite::Scenarios],
        Suite::Scenarios => [Suite::Scenarios, Suite::Random],
    }
}

fn verdict(work: &Path, first: Suite) -> Result<Verdict, String> {
    let Some(tests) = build(&work.join(COPY), &work.join("target"))? else {
        return Ok(Verdict::DoesNotCompile);
    };
    for suite in order(first) {
        let group = tests
            .iter()
            .filter(|t| (t.name == RANDOM) == (suite == Suite::Random));
        for test in group {
            let mut program = Command::new(&test.executable);
            program
                .current_dir(&test.folder)
                .env("PROPTEST_RNG_SEED", SEED)
                .env("PROPTEST_MAX_SHRINK_ITERS", "0")
                .env("PROPTEST_DISABLE_FAILURE_PERSISTENCE", "1");
            let fails = test_fails(&mut program, &work.join("logs"), TIME_LIMIT)
                .map_err(|e| format!("the {} tests gave no result: {e}", test.name))?;
            if fails {
                return Ok(Verdict::Caught(suite));
            }
        }
    }
    Ok(Verdict::Missed)
}

fn build(copy: &Path, target: &Path) -> Result<Option<Vec<Test>>, String> {
    let mut cargo = Command::new(env!("CARGO"));
    cargo
        .current_dir(copy)
        .env("CARGO_TARGET_DIR", target)
        .args(["test", "--no-run", "--locked", "--message-format=json"])
        .args(["-p", "bach-model", "-p", "bach-test", "--lib"])
        .args(["--test", RANDOM, "--test", "scenarios"]);
    let out = cargo
        .output()
        .map_err(|e| format!("cannot start {cargo:?}: {e}"))?;
    built(out.status.success(), &String::from_utf8_lossy(&out.stdout))
        .map_err(|e| format!("{e}\n{}", last_lines(&String::from_utf8_lossy(&out.stderr))))
}

pub(crate) fn last_lines(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .get(lines.len().saturating_sub(20)..)
        .unwrap_or_default()
        .join("\n")
}

fn is_saved_failures(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e == "proptest-regressions")
}

fn children(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let list = std::fs::read_dir(dir).map_err(|e| format!("cannot list {}: {e}", dir.display()))?;
    let mut paths = Vec::new();
    for entry in list {
        let entry = entry.map_err(|e| format!("cannot list {}: {e}", dir.display()))?;
        paths.push(entry.path());
    }
    paths.sort();
    Ok(paths)
}

pub fn copy_sources(root: &Path, copy: &Path) -> Result<(), String> {
    copy_files(&listed(root, copy)?)
}

fn listed(root: &Path, copy: &Path) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let emptied = resolved(copy)?;
    let mut files = Vec::new();
    for entry in COPIED {
        list_tree(&root.join(entry), &copy.join(entry), &emptied, &mut files)?;
    }
    Ok(files)
}

fn list_tree(
    from: &Path,
    to: &Path,
    emptied: &Path,
    files: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<(), String> {
    if from.is_dir() {
        if from.is_symlink() {
            return Err(format!(
                "{} is a link to a folder, and the tool does not follow those",
                from.display()
            ));
        }
        for child in children(from)? {
            let Some(name) = child.file_name() else {
                continue;
            };
            if name == "target" || is_saved_failures(&child) {
                continue;
            }
            list_tree(&child, &to.join(name), emptied, files)?;
        }
        return Ok(());
    }
    if let Ok(real) = from.canonicalize()
        && real.starts_with(emptied)
    {
        return Err(replaces(emptied, &real));
    }
    files.push((from.to_path_buf(), to.to_path_buf()));
    Ok(())
}

fn copy_files(files: &[(PathBuf, PathBuf)]) -> Result<(), String> {
    for (from, to) in files {
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        std::fs::copy(from, to)
            .map_err(|e| format!("cannot copy {} to {}: {e}", from.display(), to.display()))?;
    }
    Ok(())
}

pub(crate) fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bug(find: &str, replace: &str, caught_by: Suite) -> Bug {
        Bug {
            name: "a bug".to_string(),
            file: "crates/bach-model/src/model.rs".to_string(),
            find: find.to_string(),
            replace: replace.to_string(),
            caught_by,
        }
    }

    #[test]
    fn a_bug_is_planted_where_its_text_is_found_once() {
        let planted = plant("a < b && c", &bug("a < b", "a <= b", Suite::Random));
        assert_eq!(planted, Ok("a <= b && c".to_string()));
    }

    #[test]
    fn a_bug_whose_text_is_missing_or_repeated_is_refused() {
        let missing = plant("x", &bug("y", "z", Suite::Random));
        assert!(missing.is_err_and(|e| e.contains("found 0 times")));
        let repeated = plant("y y", &bug("y", "z", Suite::Random));
        assert!(repeated.is_err_and(|e| e.contains("found 2 times")));
        let same = plant("y", &bug("y", "y", Suite::Random));
        assert!(same.is_err_and(|e| e.contains("changes nothing")));
    }

    #[test]
    fn the_list_is_read_with_multi_line_text() {
        let text = "[[bug]]\nname = \"one\"\nfile = \"crates/bach-model/src/a.rs\"\ncaught_by = \"scenarios\"\nfind = '''\n    x\n'''\nreplace = ''\n";
        let bugs = parse(text).unwrap();
        assert_eq!(bugs.len(), 1);
        assert_eq!(bugs[0].find, "    x\n");
        assert_eq!(bugs[0].replace, "");
        assert_eq!(bugs[0].caught_by, Suite::Scenarios);
    }

    #[test]
    fn a_list_with_a_repeated_name_or_an_unknown_suite_is_refused() {
        let one = "[[bug]]\nname = \"one\"\nfile = \"crates/bach-model/src/a.rs\"\nfind = 'x'\nreplace = 'y'\n";
        let twice = format!("{one}caught_by = \"random\"\n{one}caught_by = \"random\"\n");
        assert!(parse(&twice).is_err_and(|e| e.contains("two bugs")));
        let unknown = format!("{one}caught_by = \"luck\"\n");
        assert!(parse(&unknown).is_err_and(|e| e.contains("luck")));
    }

    #[test]
    fn a_bug_in_a_file_outside_the_model_is_refused() {
        let entry = |file: &str| {
            format!(
                "[[bug]]\nname = \"one\"\nfile = \"{file}\"\ncaught_by = \"random\"\nfind = 'x'\nreplace = 'y'\n"
            )
        };
        assert!(parse(&entry("crates/bach-model/src/model.rs")).is_ok());
        for file in [
            "/home/someone/bach/crates/bach-model/src/model.rs",
            "crates/bach-model/../../outside.rs",
            "./crates/bach-model/src/model.rs",
            "crates/bach-model-old/src/model.rs",
            "crates/bach-test/src/fake.rs",
        ] {
            let refused = parse(&entry(file));
            assert!(
                refused.is_err_and(|e| e.contains("not a plain path inside")),
                "{file}"
            );
        }
    }

    fn artifact(name: &str, test: bool) -> String {
        format!(
            "{{\"reason\":\"compiler-artifact\",\"manifest_path\":\"/w/crates/bach-test/Cargo.toml\",\"target\":{{\"name\":\"{name}\"}},\"profile\":{{\"test\":{test}}},\"executable\":\"/t/debug/deps/{name}-1\"}}\n"
        )
    }

    #[test]
    fn the_built_tests_are_read_from_what_cargo_reports() {
        let messages = format!(
            "{}{}{}not json\n",
            artifact("random", true),
            artifact("scenarios", true),
            artifact("proptest", false)
        );
        let tests = built(true, &messages).unwrap().unwrap();
        let names: Vec<&str> = tests.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["random", "scenarios"]);
        assert_eq!(tests[0].executable, Path::new("/t/debug/deps/random-1"));
        assert_eq!(tests[0].folder, Path::new("/w/crates/bach-test"));
    }

    #[test]
    fn a_build_that_fails_for_another_reason_than_the_code_is_not_a_verdict() {
        let error = "{\"reason\":\"compiler-message\",\"message\":{\"level\":\"error\"}}\n";
        let warning = "{\"reason\":\"compiler-message\",\"message\":{\"level\":\"warning\"}}\n";
        assert_eq!(built(false, error), Ok(None));
        assert!(built(false, "").is_err());
        assert!(built(false, warning).is_err());
        assert!(built(false, &artifact("random", true)).is_err());
        assert!(built(true, "").is_err());
        assert!(built(true, &artifact("random", true)).is_err());
        assert!(built(true, &artifact("scenarios", true)).is_err());
    }

    #[test]
    fn only_a_test_result_counts_as_caught_or_missed() {
        let ok = "running 3 tests\ntest result: ok. 3 passed; 0 failed\n";
        let bad = "running 3 tests\ntest result: FAILED. 2 passed; 1 failed\n";
        assert_eq!(failed(Some(0), ok), Ok(false));
        assert_eq!(failed(Some(101), bad), Ok(true));
        assert!(failed(Some(101), "").is_err());
        assert!(failed(Some(101), ok).is_err());
        assert!(failed(Some(0), "").is_err());
        assert!(failed(Some(0), bad).is_err());
        assert!(failed(Some(1), bad).is_err());
        assert!(failed(Some(127), "").is_err());
        assert!(failed(None, bad).is_err());
    }

    #[test]
    fn the_suite_the_list_names_runs_first() {
        assert_eq!(order(Suite::Random), [Suite::Random, Suite::Scenarios]);
        assert_eq!(order(Suite::Scenarios), [Suite::Scenarios, Suite::Random]);
    }

    #[test]
    fn a_bug_must_be_caught_at_least_where_the_list_says() {
        let random = bug("x", "y", Suite::Random);
        let scenarios = bug("x", "y", Suite::Scenarios);
        let judged = |bug, verdict| judge(bug, Ok(verdict));
        for (bug, suite) in [
            (&random, Suite::Random),
            (&scenarios, Suite::Scenarios),
            (&scenarios, Suite::Random),
        ] {
            let caught = judged(bug, Verdict::Caught(suite));
            assert!(matches!(caught, Answer::Caught(_)), "{caught:?}");
        }
        for (bug, verdict) in [
            (&random, Verdict::Caught(Suite::Scenarios)),
            (&random, Verdict::Missed),
            (&scenarios, Verdict::Missed),
        ] {
            let missed = judged(bug, verdict);
            assert!(matches!(missed, Answer::NotNoticed(_)), "{missed:?}");
        }
    }

    #[test]
    fn every_bug_is_tried_and_one_nobody_noticed_is_told_apart_from_a_run_without_an_answer() {
        let bug = bug("x", "y", Suite::Random);
        let mut tried = Vec::new();
        let mut all = |given: Vec<(&'static str, Result<Verdict, String>)>, ends_at: &str| {
            tried.clear();
            let said = one_after_the_other(
                given.into_iter().map(|(name, ran)| (name, (name, ran))),
                |(name, ran)| {
                    tried.push(name);
                    let bug = Bug {
                        name: name.to_string(),
                        ..bug.clone()
                    };
                    match name == ends_at {
                        true => Err("cannot write the file".to_string()),
                        false => Ok(judge(&bug, ran)),
                    }
                },
            );
            (said, tried.clone())
        };
        let caught = || ("caught", Ok(Verdict::Caught(Suite::Random)));
        assert_eq!(all(vec![caught()], ""), (Ok(()), vec!["caught"]));
        let mixed = || {
            vec![
                ("late", Err("it ran too long".to_string())),
                ("broken", Ok(Verdict::DoesNotCompile)),
                ("missed", Ok(Verdict::Missed)),
                caught(),
            ]
        };
        let (said, tried) = all(mixed(), "");
        assert_eq!(tried, ["late", "broken", "missed", "caught"]);
        let said = said.unwrap_err();
        let (first, second) = said.split_once("\n\n").unwrap();
        assert!(first.starts_with("1 not noticed") && first.contains("missed: "));
        assert!(second.starts_with("2 without an answer"), "{second}");
        assert!(second.contains("late: ") && second.contains("broken: "));
        let (said, tried) = all(mixed(), "missed");
        assert_eq!(tried, ["late", "broken", "missed"]);
        let said = said.unwrap_err();
        assert!(said.starts_with("stopped at missed, the rest was not tried: cannot"));
        assert!(said.contains("2 without an answer") && !said.contains("not noticed"));
    }
}
