use std::collections::BTreeSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::pinned::{Pinned, succeeds};

pub const WLCS_REPO: &str = "https://github.com/canonical/wlcs";
pub const WLCS_COMMIT: &str = "1f6863933c60de45c299422d56a51d8cfd5d11e0";
pub const GAPS: &str = "crates/bach-wlcs/gaps.toml";
pub const USAGE: &str = "usage: cargo xtask wlcs [--wlcs PATH]";
pub const REASONS: [(&str, &str); 5] = [
    (
        "input",
        "needs a pointer, touch or keyboard, which Bach does not offer before M6",
    ),
    (
        "safe",
        "asks safe mode to maximize or fullscreen a window, which only a window manager does",
    ),
    ("output", "needs wl_output, which Bach does not offer yet"),
    (
        "wlcs",
        "the test attaches a picture before the first configure, which the protocol forbids and Bach refuses",
    ),
    (
        "smithay",
        "Smithay does not send the protocol error the test expects, or sends another one",
    ),
];
const RUN_LIMIT: Duration = Duration::from_secs(900);
pub const SHARDS: usize = 16;
const CLAIM: &str = ".bach-wlcs-cache";
const PLUGIN: &str = "libbach_wlcs.so";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
    pub pattern: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub groups: Vec<String>,
    pub gaps: Vec<Gap>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Failed,
    Skipped,
}

pub type Results = Vec<(String, Outcome)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub passed: usize,
    pub skipped: usize,
    pub gaps: usize,
}

fn patterns(value: &toml::Value, what: &str) -> Result<Vec<String>, String> {
    let list = value
        .as_array()
        .ok_or_else(|| format!("{what} is not a list"))?;
    let mut out = Vec::new();
    for item in list {
        let pattern = item
            .as_str()
            .ok_or_else(|| format!("{what} holds something that is not text"))?;
        if pattern.is_empty() || pattern.contains([':', '-', ' ']) {
            return Err(format!(
                "{what} holds {pattern:?}; a test name is not empty and has no ':', '-' or space"
            ));
        }
        out.push(pattern.to_string());
    }
    Ok(out)
}

pub fn plan(text: &str) -> Result<Plan, String> {
    let table: toml::Table = toml::from_str(text).map_err(|e| format!("cannot read: {e}"))?;
    for key in table.keys() {
        if key != "groups" && key != "gaps" {
            return Err(format!("unknown key {key}"));
        }
    }
    let groups = patterns(table.get("groups").ok_or("no groups")?, "groups")?;
    if groups.is_empty() {
        return Err("groups is empty".to_string());
    }
    let mut gaps = Vec::new();
    if let Some(listed) = table.get("gaps") {
        let listed = listed.as_table().ok_or("gaps is not a table")?;
        for (reason, value) in listed {
            if !REASONS.iter().any(|(known, _)| known == reason) {
                return Err(format!("unknown reason {reason}"));
            }
            for pattern in patterns(value, &format!("gaps.{reason}"))? {
                gaps.push(Gap {
                    pattern,
                    reason: reason.clone(),
                });
            }
        }
    }
    let mut seen = BTreeSet::new();
    for gap in &gaps {
        if !seen.insert(gap.pattern.as_str()) {
            return Err(format!("{} is listed twice", gap.pattern));
        }
    }
    Ok(Plan { groups, gaps })
}

pub fn filter(include: &[String], exclude: &[String]) -> String {
    let mut text = include.join(":");
    if !exclude.is_empty() {
        text.push('-');
        text.push_str(&exclude.join(":"));
    }
    text
}

pub fn matches(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    let mut p = 0;
    let mut n = 0;
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(&c) if c == '?' || Some(&c) == name.get(n) => {
                p += 1;
                n += 1;
            }
            _ => match star {
                Some((at, from)) => {
                    p = at + 1;
                    n = from + 1;
                    star = Some((at, from + 1));
                }
                None => return false,
            },
        }
    }
    pattern
        .get(p..)
        .is_some_and(|rest| rest.iter().all(|&c| c == '*'))
}

pub fn outcomes(json: &str) -> Result<Results, String> {
    let report: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("cannot read WLCS's results: {e}"))?;
    let suites = report
        .get("testsuites")
        .and_then(serde_json::Value::as_array)
        .ok_or("WLCS's results list no test suites")?;
    let mut out = Vec::new();
    for suite in suites {
        let suite_name = suite
            .get("name")
            .and_then(serde_json::Value::as_str)
            .ok_or("a test suite in WLCS's results has no name")?;
        let tests = suite
            .get("testsuite")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| format!("{suite_name} lists no tests"))?;
        for test in tests {
            let name = test
                .get("name")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| format!("a test of {suite_name} has no name"))?;
            let skipped = test.get("wlcs-skip-test").is_some()
                || test.get("result").and_then(serde_json::Value::as_str) == Some("SKIPPED");
            let failed = test
                .get("failures")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|failures| !failures.is_empty());
            let outcome = if skipped {
                Outcome::Skipped
            } else if failed {
                Outcome::Failed
            } else {
                Outcome::Passed
            };
            out.push((format!("{suite_name}.{name}"), outcome));
        }
    }
    Ok(out)
}

pub fn judged(plan: &Plan, run: &Results, gaps: &Results) -> Result<Summary, Vec<String>> {
    let mut problems = Vec::new();
    for (name, outcome) in run {
        if *outcome == Outcome::Failed {
            problems.push(format!("{name} failed"));
        }
    }
    let passed = run.iter().filter(|(_, o)| *o == Outcome::Passed).count();
    if passed == 0 {
        problems.push("no test passed, so WLCS cannot have run against Bach".to_string());
    }
    for group in &plan.groups {
        let selects = run
            .iter()
            .chain(gaps.iter())
            .any(|(name, _)| matches(group, name));
        if !selects {
            problems.push(format!(
                "the group {group} selects no test of WLCS; correct or remove it"
            ));
        }
    }
    for gap in &plan.gaps {
        let found: Vec<&(String, Outcome)> = gaps
            .iter()
            .filter(|(name, _)| matches(&gap.pattern, name))
            .collect();
        if found.is_empty() {
            problems.push(format!(
                "the gap {} matches no test of WLCS; take it off the list",
                gap.pattern
            ));
        }
        for (name, outcome) in found {
            match outcome {
                Outcome::Failed => {}
                Outcome::Passed => problems.push(format!(
                    "{name} is listed as a gap ({}) but passes now; take it off the list",
                    gap.reason
                )),
                Outcome::Skipped => problems.push(format!(
                    "{name} is listed as a gap ({}) but WLCS skipped it, so it was not seen to fail",
                    gap.reason
                )),
            }
        }
    }
    if problems.is_empty() {
        Ok(Summary {
            passed,
            skipped: run.iter().filter(|(_, o)| *o == Outcome::Skipped).count(),
            gaps: gaps.iter().filter(|(_, o)| *o == Outcome::Failed).count(),
        })
    } else {
        Err(problems)
    }
}

pub fn run(root: &Path, words: &[String]) -> Result<(), String> {
    let given = match words {
        [] => None,
        [flag, path] if flag == "--wlcs" => Some(PathBuf::from(path)),
        _ => return Err(USAGE.to_string()),
    };
    let gaps_path = root.join(GAPS);
    let text = fs::read_to_string(&gaps_path)
        .map_err(|e| format!("cannot read {}: {e}", gaps_path.display()))?;
    let plan = plan(&text).map_err(|e| format!("{}: {e}", gaps_path.display()))?;
    let (wlcs, _built) = match given {
        Some(path) => (path, None),
        None => {
            let built = built()?;
            (built.binary.clone(), Some(built))
        }
    };
    succeeds(Command::new(env!("CARGO")).current_dir(root).args([
        "build",
        "--quiet",
        "-p",
        "bach-wlcs",
    ]))?;
    let xtask = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let plugin = xtask
        .parent()
        .ok_or("cannot find the plugin next to this program")?
        .join(PLUGIN);
    let gap_patterns: Vec<String> = plan.gaps.iter().map(|gap| gap.pattern.clone()).collect();
    println!("wlcs: the groups Bach must pass");
    let ran = tests(
        &wlcs,
        &plugin,
        &filter(&plan.groups, &gap_patterns),
        "groups",
    )?;
    println!("wlcs: the known gaps, which must still fail");
    let gaps = if gap_patterns.is_empty() {
        Vec::new()
    } else {
        tests(&wlcs, &plugin, &filter(&gap_patterns, &[]), "gaps")?
    };
    match judged(&plan, &ran, &gaps) {
        Ok(summary) => {
            println!(
                "wlcs: {} tests passed, {} were skipped, {} known gaps still fail",
                summary.passed, summary.skipped, summary.gaps
            );
            for (reason, meaning) in REASONS {
                let count = plan.gaps.iter().filter(|gap| gap.reason == reason).count();
                if count > 0 {
                    println!("wlcs: gaps \"{reason}\" ({count} patterns): {meaning}");
                }
            }
            Ok(())
        }
        Err(problems) => Err(problems.join("\n")),
    }
}

fn tests(wlcs: &Path, plugin: &Path, filter: &str, what: &str) -> Result<Results, String> {
    sharded(|| Command::new(wlcs), SHARDS, plugin, filter, what)
}

pub fn sharded(
    command: impl Fn() -> Command + Sync,
    shards: usize,
    plugin: &Path,
    filter: &str,
    what: &str,
) -> Result<Results, String> {
    let ended: Vec<Result<Results, String>> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..shards)
            .map(|index| {
                let command = &command;
                scope.spawn(move || {
                    let mut shard = command();
                    shard
                        .env("GTEST_TOTAL_SHARDS", shards.to_string())
                        .env("GTEST_SHARD_INDEX", index.to_string());
                    tests_with(shard, plugin, filter, &format!("{what}-{index}"))
                })
            })
            .collect();
        running
            .into_iter()
            .map(|shard| {
                shard
                    .join()
                    .unwrap_or_else(|_| Err("a shard of WLCS could not be watched".to_string()))
            })
            .collect()
    });
    let mut results = Vec::new();
    let mut problems = Vec::new();
    for (index, shard) in ended.into_iter().enumerate() {
        match shard {
            Ok(found) => results.extend(found),
            Err(problem) => problems.push(format!("{what}, shard {index} of {shards}: {problem}")),
        }
    }
    if problems.is_empty() {
        Ok(results)
    } else {
        Err(problems.join("\n"))
    }
}

fn tests_with(
    mut command: Command,
    plugin: &Path,
    filter: &str,
    what: &str,
) -> Result<Results, String> {
    let report = plugin
        .parent()
        .ok_or("the plugin has no folder")?
        .join(format!("wlcs-{what}.json"));
    if report.exists() {
        fs::remove_file(&report).map_err(|e| format!("cannot remove {}: {e}", report.display()))?;
    }
    command
        .arg(plugin)
        .arg(format!("--gtest_filter={filter}"))
        .arg(format!("--gtest_output=json:{}", report.display()))
        .arg("--gtest_brief=1");
    let ended = crate::vm::within(&command, "WLCS", RUN_LIMIT)?;
    let json = fs::read_to_string(&report).map_err(|e| {
        format!(
            "WLCS ended ({ended}) without writing its results to {}: {e}",
            report.display()
        )
    })?;
    let _ = fs::remove_file(&report);
    let results = outcomes(&json)?;
    normal(ended.code(), &results)?;
    Ok(results)
}

pub fn normal(code: Option<i32>, results: &Results) -> Result<(), String> {
    let failed = results.iter().any(|(_, o)| *o == Outcome::Failed);
    match code {
        Some(0) => Ok(()),
        Some(1) if failed => Ok(()),
        Some(code) => Err(format!(
            "WLCS ended with code {code}, which its results do not explain; it may have crashed after writing them"
        )),
        None => Err("WLCS was ended by a signal".to_string()),
    }
}

fn cache_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("BACH_WLCS_CACHE") {
        return Ok(PathBuf::from(dir));
    }
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".cache/bach-wlcs"))
        .ok_or_else(|| "neither BACH_WLCS_CACHE nor HOME is set".to_string())
}

fn claim(cache: &Path) -> Result<(), String> {
    let marker = cache.join(CLAIM);
    if !marker.is_file() {
        fs::create_dir_all(cache).map_err(|e| format!("cannot create {}: {e}", cache.display()))?;
        let mut listing =
            fs::read_dir(cache).map_err(|e| format!("cannot list {}: {e}", cache.display()))?;
        if listing.next().is_none() {
            fs::write(&marker, "")
                .map_err(|e| format!("cannot write {}: {e}", marker.display()))?;
        }
    }
    if marker.is_file() {
        Ok(())
    } else {
        Err(format!(
            "{} holds files that cargo xtask wlcs did not put there; point BACH_WLCS_CACHE at a new or empty folder",
            cache.display()
        ))
    }
}

pub fn stale(names: &[String], current: &str) -> Vec<String> {
    names
        .iter()
        .filter(|name| {
            let stem = name.strip_suffix(".partial").unwrap_or(name);
            stem.strip_prefix("wlcs-").is_some_and(|commit| {
                commit.len() == 40 && commit.chars().all(|c| c.is_ascii_hexdigit())
            }) && name.as_str() != current
        })
        .cloned()
        .collect()
}

pub struct Built {
    pub binary: PathBuf,
    _in_use: File,
}

fn built() -> Result<Built, String> {
    let cache = cache_dir()?;
    claim(&cache)?;
    let lock_path = cache.join("cache.lock");
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|e| format!("cannot open {}: {e}", lock_path.display()))?;
    let locked = |result: std::io::Result<()>| {
        result.map_err(|e| format!("cannot lock {}: {e}", lock_path.display()))
    };
    let name = format!("wlcs-{WLCS_COMMIT}");
    let folder = cache.join(&name);
    let binary = folder.join("build/wlcs");
    locked(lock.lock_shared())?;
    if !binary.is_file() {
        locked(lock.unlock())?;
        locked(lock.lock())?;
        if !binary.is_file() {
            build(&cache, &name, &folder)?;
        }
    }
    if binary.is_file() {
        Ok(Built {
            binary,
            _in_use: lock,
        })
    } else {
        Err(format!("{} vanished from the cache", binary.display()))
    }
}

fn build(cache: &Path, name: &str, folder: &Path) -> Result<(), String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(cache).map_err(|e| format!("cannot list {}: {e}", cache.display()))? {
        let entry = entry.map_err(|e| format!("cannot list {}: {e}", cache.display()))?;
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    for old in stale(&names, name) {
        let path = cache.join(&old);
        println!("wlcs: removing {} from the cache", path.display());
        fs::remove_dir_all(&path).map_err(|e| format!("cannot remove {}: {e}", path.display()))?;
    }
    let staging = cache.join(format!("{name}.partial"));
    println!("wlcs: fetching and building WLCS {WLCS_COMMIT}");
    Pinned {
        repo: WLCS_REPO,
        commit: WLCS_COMMIT,
    }
    .fetch(&staging)?;
    succeeds(
        Command::new("cmake")
            .arg("-S")
            .arg(&staging)
            .arg("-B")
            .arg(staging.join("build"))
            .args([
                "-DWLCS_BUILD_ASAN=OFF",
                "-DWLCS_BUILD_TSAN=OFF",
                "-DWLCS_BUILD_UBSAN=OFF",
            ]),
    )?;
    let jobs = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    succeeds(
        Command::new("cmake")
            .arg("--build")
            .arg(staging.join("build"))
            .arg("--parallel")
            .arg(jobs.to_string()),
    )?;
    fs::rename(&staging, folder)
        .map_err(|e| format!("cannot keep the built WLCS in {}: {e}", folder.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::DirBuilderExt;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_string()).collect()
    }

    #[test]
    fn the_list_in_the_repository_reads() {
        let text = fs::read_to_string(crate::workspace_root().join(GAPS)).unwrap();
        let plan = plan(&text).unwrap();
        assert!(!plan.groups.is_empty());
        assert!(
            plan.gaps
                .iter()
                .all(|gap| REASONS.iter().any(|(r, _)| *r == gap.reason))
        );
    }

    #[test]
    fn a_plan_is_read_with_its_reasons() {
        let plan = plan(
            "groups = [\"A.*\", \"B.*\"]\n[gaps]\ninput = [\"A.one\"]\nsmithay = [\"B.*_error\"]\n",
        )
        .unwrap();
        assert_eq!(plan.groups, names(&["A.*", "B.*"]));
        assert_eq!(
            plan.gaps,
            vec![
                Gap {
                    pattern: "A.one".to_string(),
                    reason: "input".to_string()
                },
                Gap {
                    pattern: "B.*_error".to_string(),
                    reason: "smithay".to_string()
                },
            ]
        );
    }

    #[test]
    fn a_plan_with_a_mistake_is_refused() {
        assert!(plan("[gaps]\ninput = [\"A.one\"]\n").is_err());
        assert!(plan("groups = []\n").is_err());
        assert!(plan("groups = [\"A.*\"]\n[gaps]\nlater = [\"A.one\"]\n").is_err());
        assert!(
            plan("groups = [\"A.*\"]\n[gaps]\ninput = [\"A.one\"]\nwlcs = [\"A.one\"]\n").is_err()
        );
        assert!(plan("groups = [\"A.*:B.*\"]\n").is_err());
        assert!(plan("groups = [\"A.*-B.*\"]\n").is_err());
        assert!(plan("groups = [\"\"]\n").is_err());
        assert!(plan("groups = [\"A.*\"]\nmore = 1\n").is_err());
        assert!(plan("groups = [3]\n").is_err());
    }

    #[test]
    fn the_filter_runs_the_groups_without_the_gaps() {
        assert_eq!(filter(&names(&["A.*", "B.*"]), &[]), "A.*:B.*");
        assert_eq!(
            filter(&names(&["A.*", "B.*"]), &names(&["A.one", "B.two"])),
            "A.*:B.*-A.one:B.two"
        );
    }

    #[test]
    fn patterns_match_as_in_gtest() {
        assert!(matches("A.*", "A.one"));
        assert!(matches("*/Test.placed/*", "Anchor/Test.placed/3"));
        assert!(matches("A.?ne", "A.one"));
        assert!(matches("A.one", "A.one"));
        assert!(matches("*", ""));
        assert!(matches("C.*_pointer", "C.moves_under_pointer"));
        assert!(!matches("C.*_pointer", "C.enters_output"));
        assert!(!matches("A.one", "A.ones"));
        assert!(!matches("A.*", "B.one"));
        assert!(!matches("A.?", "A."));
        assert!(matches("*a*b*", "xxaxxbxx"));
        assert!(!matches("*a*b", "xxaxxbxx"));
    }

    #[test]
    fn results_tell_passed_failed_and_skipped_apart() {
        let json = r#"{"testsuites": [
            {"name": "S", "testsuite": [
                {"name": "passes", "result": "COMPLETED"},
                {"name": "fails", "result": "COMPLETED", "failures": [{"failure": "x"}]},
                {"name": "lacks", "result": "COMPLETED", "failures": [{"failure": "x"}], "wlcs-skip-test": "y"},
                {"name": "skipped", "result": "SKIPPED"}
            ]},
            {"name": "P/T", "testsuite": [{"name": "case/0", "failures": []}]}
        ]}"#;
        assert_eq!(
            outcomes(json).unwrap(),
            vec![
                ("S.passes".to_string(), Outcome::Passed),
                ("S.fails".to_string(), Outcome::Failed),
                ("S.lacks".to_string(), Outcome::Skipped),
                ("S.skipped".to_string(), Outcome::Skipped),
                ("P/T.case/0".to_string(), Outcome::Passed),
            ]
        );
        assert!(outcomes("{}").is_err());
        assert!(outcomes("not json").is_err());
    }

    fn results(list: &[(&str, Outcome)]) -> Results {
        list.iter()
            .map(|(name, o)| ((*name).to_string(), *o))
            .collect()
    }

    fn two_gaps() -> Plan {
        plan("groups = [\"A.*\"]\n[gaps]\ninput = [\"A.g*\"]\nsmithay = [\"A.h\"]\n").unwrap()
    }

    #[test]
    fn a_clean_run_is_summed_up() {
        let summary = judged(
            &two_gaps(),
            &results(&[("A.one", Outcome::Passed), ("A.two", Outcome::Skipped)]),
            &results(&[
                ("A.g1", Outcome::Failed),
                ("A.g2", Outcome::Failed),
                ("A.h", Outcome::Failed),
            ]),
        )
        .unwrap();
        assert_eq!(
            summary,
            Summary {
                passed: 1,
                skipped: 1,
                gaps: 3
            }
        );
    }

    #[test]
    fn a_failure_outside_the_gaps_fails_the_run() {
        let problems = judged(
            &two_gaps(),
            &results(&[("A.one", Outcome::Passed), ("A.two", Outcome::Failed)]),
            &results(&[("A.g1", Outcome::Failed), ("A.h", Outcome::Failed)]),
        )
        .unwrap_err();
        assert_eq!(problems, names(&["A.two failed"]));
    }

    #[test]
    fn a_gap_that_passes_now_or_matches_nothing_fails_the_run() {
        let problems = judged(
            &two_gaps(),
            &results(&[("A.one", Outcome::Passed)]),
            &results(&[("A.g1", Outcome::Passed), ("A.g2", Outcome::Failed)]),
        )
        .unwrap_err();
        assert_eq!(
            problems,
            names(&[
                "A.g1 is listed as a gap (input) but passes now; take it off the list",
                "the gap A.h matches no test of WLCS; take it off the list",
            ])
        );
    }

    #[test]
    fn a_gap_that_wlcs_skipped_was_not_seen_to_fail() {
        let problems = judged(
            &two_gaps(),
            &results(&[("A.one", Outcome::Passed), ("A.two", Outcome::Skipped)]),
            &results(&[
                ("A.g1", Outcome::Failed),
                ("A.g2", Outcome::Skipped),
                ("A.h", Outcome::Failed),
            ]),
        )
        .unwrap_err();
        assert_eq!(
            problems,
            names(&[
                "A.g2 is listed as a gap (input) but WLCS skipped it, so it was not seen to fail"
            ])
        );
    }

    #[test]
    fn every_group_must_select_a_test_of_either_run() {
        let plan =
            plan("groups = [\"A.*\", \"G.*\", \"Typo.*\"]\n[gaps]\ninput = [\"G.*\"]\n").unwrap();
        let problems = judged(
            &plan,
            &results(&[("A.one", Outcome::Passed)]),
            &results(&[("G.one", Outcome::Failed)]),
        )
        .unwrap_err();
        assert_eq!(
            problems,
            names(&["the group Typo.* selects no test of WLCS; correct or remove it"])
        );
    }

    #[test]
    fn only_a_normal_end_of_wlcs_is_taken() {
        let clean = results(&[("A.one", Outcome::Passed), ("A.two", Outcome::Skipped)]);
        let failing = results(&[("A.one", Outcome::Passed), ("A.g", Outcome::Failed)]);
        assert_eq!(normal(Some(0), &clean), Ok(()));
        assert_eq!(normal(Some(0), &failing), Ok(()));
        assert_eq!(normal(Some(1), &failing), Ok(()));
        assert!(normal(Some(1), &clean).is_err());
        assert!(normal(Some(134), &failing).is_err());
        assert!(normal(Some(139), &clean).is_err());
        assert!(normal(None, &clean).is_err());
    }

    fn private_folder() -> PathBuf {
        let target = std::env::current_exe().unwrap();
        let near = target.parent().unwrap();
        for attempt in 0..100 {
            let folder = near.join(format!("xtask-wlcs-{}-{attempt}", std::process::id()));
            match fs::DirBuilder::new().mode(0o700).create(&folder) {
                Ok(()) => return folder,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("cannot make {}: {e}", folder.display()),
            }
        }
        panic!("no free folder for the stand-in near {}", near.display());
    }

    #[test]
    fn a_wlcs_that_writes_good_results_and_then_crashes_fails_the_run() {
        let folder = private_folder();
        let stand_in = folder.join("wlcs");
        fs::write(
            &stand_in,
            "#!/bin/sh\nfor word in \"$@\"; do case \"$word\" in --gtest_output=json:*) out=\"${word#--gtest_output=json:}\";; esac; done\nprintf '{\"testsuites\": [{\"name\": \"S\", \"testsuite\": [{\"name\": \"t\"}]}]}' > \"$out\"\nexit \"$CODE\"\n",
        )
        .unwrap();
        fs::set_permissions(
            &stand_in,
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .unwrap();
        let plugin = folder.join(PLUGIN);
        let run = |code: &str| {
            let mut command = Command::new(&stand_in);
            command.env("CODE", code);
            tests_with(command, &plugin, "S.*", "stand-in")
        };
        assert_eq!(run("0"), Ok(results(&[("S.t", Outcome::Passed)])));
        let crashed = run("134").unwrap_err();
        assert!(crashed.contains("code 134"), "{crashed}");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn wlcs_runs_in_shards_side_by_side_and_their_results_are_joined() {
        let folder = private_folder();
        let stand_in = folder.join("wlcs");
        fs::write(
            &stand_in,
            "#!/bin/sh\nfor word in \"$@\"; do case \"$word\" in --gtest_output=json:*) out=\"${word#--gtest_output=json:}\";; esac; done\ntouch \"$MARKS/$GTEST_SHARD_INDEX\"\nwaited=0\nwhile [ \"$(ls \"$MARKS\" | wc -l)\" -lt \"$GTEST_TOTAL_SHARDS\" ]; do waited=$((waited + 1)); if [ \"$waited\" -gt 200 ]; then exit 3; fi; sleep 0.05; done\nprintf '{\"testsuites\": [{\"name\": \"S\", \"testsuite\": [{\"name\": \"t%s_of_%s\"}]}]}' \"$GTEST_SHARD_INDEX\" \"$GTEST_TOTAL_SHARDS\" > \"$out\"\ncase \" $BAD \" in *\" $GTEST_SHARD_INDEX \"*) exit 134;; esac\n",
        )
        .unwrap();
        fs::set_permissions(
            &stand_in,
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .unwrap();
        let plugin = folder.join(PLUGIN);
        let run = |bad: &str, marks: &str| {
            let marks = folder.join(marks);
            fs::create_dir_all(&marks).unwrap();
            sharded(
                || {
                    let mut command = Command::new(&stand_in);
                    command.env("BAD", bad).env("MARKS", &marks);
                    command
                },
                4,
                &plugin,
                "S.*",
                "stand-in",
            )
        };
        let mut joined = run("none", "first").unwrap();
        joined.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            joined,
            results(&[
                ("S.t0_of_4", Outcome::Passed),
                ("S.t1_of_4", Outcome::Passed),
                ("S.t2_of_4", Outcome::Passed),
                ("S.t3_of_4", Outcome::Passed),
            ])
        );
        let crashed = run("1 2", "second").unwrap_err();
        assert!(crashed.contains("stand-in, shard 1 of 4: "), "{crashed}");
        assert!(crashed.contains("stand-in, shard 2 of 4: "), "{crashed}");
        assert_eq!(crashed.matches("code 134").count(), 2, "{crashed}");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_run_where_nothing_passed_fails() {
        let problems = judged(
            &plan("groups = [\"A.*\"]\n").unwrap(),
            &results(&[("A.one", Outcome::Skipped)]),
            &Vec::new(),
        )
        .unwrap_err();
        assert_eq!(
            problems,
            names(&["no test passed, so WLCS cannot have run against Bach"])
        );
    }

    #[test]
    fn only_older_builds_of_wlcs_are_stale() {
        let current = format!("wlcs-{WLCS_COMMIT}");
        let older = format!("wlcs-{}", "a".repeat(40));
        let partial = format!("{current}.partial");
        let listed = vec![
            current.clone(),
            older.clone(),
            partial.clone(),
            ".bach-wlcs-cache".to_string(),
            "cache.lock".to_string(),
            "wlcs-notacommit".to_string(),
        ];
        assert_eq!(stale(&listed, &current), vec![older, partial]);
    }
}
