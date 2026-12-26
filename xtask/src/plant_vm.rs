use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::guest;
use crate::plant::{Answer, contained, fresh_copy, last_lines, one_after_the_other, swap, write};
use crate::vm::within;

pub const LIST: &str = "vm/planted-bugs.toml";
pub const BACH: &str = "crates/bach-core";
const WORK: &str = "planted-vm-bugs";
const FAILED: &str = "xtask: the VM test failed: ";
const TIME_LIMIT: Duration = Duration::from_secs(1500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bug {
    pub name: String,
    pub file: String,
    pub find: String,
    pub replace: String,
    pub says: String,
    pub first: Option<guest::Part>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Caught,
    Missed,
    FailedAnotherWay,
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
        if bugs.iter().any(|b| b.name == name) {
            return Err(format!("two bugs are named {name}"));
        }
        let file = field("file")?;
        let path = Path::new(&file);
        let plain = path.components().all(|c| matches!(c, Component::Normal(_)));
        if !plain || !path.starts_with(BACH) {
            return Err(format!("{name}: {file} is not a plain path inside {BACH}"));
        }
        let says = field("says")?;
        if says.trim().is_empty() {
            return Err(format!("{name}: says is empty, so any failure would count"));
        }
        let first = entry
            .get("first")
            .map(|first| {
                guest::Part::named(first.as_str().unwrap_or_default())
                    .ok_or_else(|| format!("{name}: first is no part of the VM test"))
            })
            .transpose()?;
        bugs.push(Bug {
            file,
            find: field("find")?,
            replace: field("replace")?,
            says,
            first,
            name,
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

pub fn planted(source: &str, bug: &Bug) -> Result<String, String> {
    swap(source, &bug.name, &bug.file, &bug.find, &bug.replace)
}

pub fn verdict(passed: bool, output: &str, says: &str) -> Verdict {
    if passed {
        return Verdict::Missed;
    }
    let named = output
        .lines()
        .filter_map(|line| line.strip_prefix(FAILED))
        .any(|why| why.contains(says));
    if named {
        Verdict::Caught
    } else {
        Verdict::FailedAnotherWay
    }
}

pub fn judge(bug: &Bug, ran: Result<(bool, String), String>) -> Answer {
    let of_it = |why: &str| format!("{}: {why}", bug.name);
    let (passed, output) = match ran {
        Ok(ended) => ended,
        Err(why) => return Answer::None(of_it(&why)),
    };
    match verdict(passed, &output, &bug.says) {
        Verdict::Caught => Answer::Caught("caught".to_string()),
        Verdict::Missed => Answer::NotNoticed(of_it("the VM test passes with it")),
        Verdict::FailedAnotherWay => Answer::None(of_it(&format!(
            "the VM test failed, but did not say {:?}; it said {:?}\n{}",
            bug.says,
            output
                .lines()
                .find_map(|line| line.strip_prefix(FAILED))
                .unwrap_or("nothing"),
            last_lines(&output)
        ))),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub number: usize,
    pub of: usize,
}

pub const MOST_PARTS: usize = 16;

impl Part {
    pub fn read(text: &str) -> Result<Part, String> {
        let wrong =
            || format!("a part is written K/N with 1 <= K <= N <= {MOST_PARTS}, not {text:?}");
        let (number, of) = text.split_once('/').ok_or_else(wrong)?;
        let number: usize = number.parse().map_err(|_| wrong())?;
        let of: usize = of.parse().map_err(|_| wrong())?;
        if number == 0 || number > of || of > MOST_PARTS {
            return Err(wrong());
        }
        Ok(Part { number, of })
    }

    pub fn holds(self, index: usize) -> bool {
        index % self.of + 1 == self.number
    }
}

pub fn part_of(names: &[String], part: Part) -> Vec<String> {
    names
        .iter()
        .enumerate()
        .filter(|(index, _)| part.holds(*index))
        .map(|(_, name)| name.clone())
        .collect()
}

pub fn run_part(root: &Path, part: Part) -> Result<(), String> {
    let all: Vec<String> = load(root)?.into_iter().map(|bug| bug.name).collect();
    let names = part_of(&all, part);
    println!(
        "part {} of {}: {} of the {} planted bugs",
        part.number,
        part.of,
        names.len(),
        all.len()
    );
    if names.is_empty() {
        return Ok(());
    }
    run(root, &names)
}

pub fn run(root: &Path, only: &[String]) -> Result<(), String> {
    let bugs = load(root)?;
    for name in only {
        if !bugs.iter().any(|b| &b.name == name) {
            return Err(format!("no planted bug is named {name}"));
        }
    }
    for bug in &bugs {
        planted(&read(&root.join(&bug.file))?, bug)?;
    }
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| "target".into(), PathBuf::from);
    let work = root.join(target).join(WORK);
    let (_claimed, copy) = fresh_copy(root, &work)?;
    let (passed, output) = vm_test(&copy, &work, None)?;
    if !passed {
        return Err(format!(
            "the VM test fails before any bug is planted\n{}",
            last_lines(&output)
        ));
    }
    println!("the VM test passes before any bug is planted");
    let chosen = bugs
        .iter()
        .filter(|b| only.is_empty() || only.contains(&b.name));
    one_after_the_other(chosen.map(|bug| (bug.name.as_str(), bug)), |bug| {
        let path = contained(&copy, &bug.file)?;
        let original = read(&path)?;
        write(&path, &planted(&original, bug)?)?;
        let ran = vm_test(&copy, &work, bug.first);
        write(&path, &original)?;
        Ok(judge(bug, ran))
    })
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn vm_test(copy: &Path, work: &Path, first: Option<guest::Part>) -> Result<(bool, String), String> {
    let mut cargo = Command::new(env!("CARGO"));
    cargo
        .current_dir(copy)
        .env("CARGO_TARGET_DIR", work.join("target"))
        .env("CARGO_PROFILE_DEV_DEBUG", "0")
        .env(crate::vm::FIRST_PROBLEM, "1")
        .env_remove(crate::vm::THOUSAND_RESTARTS)
        .env(crate::vm::FIRST_PART, first.map_or("", guest::Part::word))
        .args(["xtask", "vm-test"]);
    logged(
        &cargo,
        &work.join("vm-test.log"),
        "the VM test of the copy",
        TIME_LIMIT,
    )
}

pub fn logged(
    program: &Command,
    log: &Path,
    what: &str,
    limit: Duration,
) -> Result<(bool, String), String> {
    let mut shell = Command::new("sh");
    shell
        .args(["-c", r#"log=$1; shift; exec "$@" >"$log" 2>&1"#, "sh"])
        .arg(log)
        .arg(program.get_program())
        .args(program.get_args());
    if let Some(folder) = program.get_current_dir() {
        shell.current_dir(folder);
    }
    for (key, value) in program.get_envs() {
        match value {
            Some(value) => shell.env(key, value),
            None => shell.env_remove(key),
        };
    }
    match std::fs::remove_file(log) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(format!("cannot remove {}: {e}", log.display()));
        }
        _ => {}
    }
    let ended = within(&shell, what, limit);
    let said = std::fs::read(log).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    match (ended, said) {
        (Ok(status), Ok(output)) => Ok((status.success(), output)),
        (Ok(_), Err(e)) => Err(format!("cannot read {}: {e}", log.display())),
        (Err(problem), Ok(output)) => Err(format!("{problem}\n{}", last_lines(&output))),
        (Err(problem), Err(_)) => Err(problem),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = r#"
[[bug]]
name = "no switch-off before a sleep"
file = "crates/bach-core/src/adapter/driver.rs"
find = "a"
replace = "b"
says = "when bach let the sleep go ahead"
"#;

    #[test]
    fn a_part_is_read_from_k_slash_n() {
        assert_eq!(Part::read("1/4"), Ok(Part { number: 1, of: 4 }));
        assert_eq!(Part::read("4/4"), Ok(Part { number: 4, of: 4 }));
        assert_eq!(Part::read("1/1"), Ok(Part { number: 1, of: 1 }));
        for wrong in [
            "0/4", "5/4", "1/0", "1/17", "4", "a/4", "1/b", "", "1/4/2", "-1/4",
        ] {
            assert!(Part::read(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_bugs_are_dealt_out_to_the_parts() {
        let names: Vec<String> = (0..7).map(|index| format!("bug {index}")).collect();
        let mut dealt = Vec::new();
        for number in 1..=4 {
            let part = part_of(&names, Part { number, of: 4 });
            assert!(part.len() <= 2, "{part:?}");
            dealt.extend(part);
        }
        dealt.sort();
        assert_eq!(dealt, names);
        let one = vec!["alone".to_string()];
        assert_eq!(part_of(&one, Part { number: 1, of: 4 }), one);
        assert!(part_of(&one, Part { number: 2, of: 4 }).is_empty());
    }

    #[test]
    fn the_parts_take_every_bug_once() {
        for of in 1..=MOST_PARTS {
            for index in 0..100 {
                let holders = (1..=of)
                    .filter(|number| {
                        Part {
                            number: *number,
                            of,
                        }
                        .holds(index)
                    })
                    .count();
                assert_eq!(holders, 1, "bug {index} in {of} parts");
            }
        }
        let first = Part { number: 1, of: 4 };
        let taken: Vec<usize> = (0..10).filter(|index| first.holds(*index)).collect();
        assert_eq!(taken, vec![0, 4, 8]);
    }

    #[test]
    fn the_list_is_read() {
        let bugs = parse(ONE).unwrap();
        assert_eq!(bugs.len(), 1);
        let bug = bugs.first().unwrap();
        assert_eq!(bug.name, "no switch-off before a sleep");
        assert_eq!(bug.file, "crates/bach-core/src/adapter/driver.rs");
        assert_eq!(bug.says, "when bach let the sleep go ahead");
        assert_eq!(bug.first, None);
        let named = parse(&format!("{ONE}first = \"--managed\"\n")).unwrap();
        assert_eq!(named[0].first, Some(guest::Part::Managed));
    }

    #[test]
    fn a_list_with_a_repeated_name_a_file_outside_bach_or_no_message_is_refused() {
        let twice = format!("{ONE}{ONE}");
        assert!(parse(&twice).unwrap_err().contains("two bugs"));
        for elsewhere in [
            "xtask/src/guest.rs",
            "crates/bach-core/../../xtask/src/guest.rs",
            "/etc/passwd",
        ] {
            let moved = ONE.replace("crates/bach-core/src/adapter/driver.rs", elsewhere);
            assert!(parse(&moved).unwrap_err().contains("not a plain path"));
        }
        let silent = ONE.replace("when bach let the sleep go ahead", " ");
        assert!(parse(&silent).unwrap_err().contains("says is empty"));
        let unsaid = ONE.replace("says = ", "said = ");
        assert!(parse(&unsaid).unwrap_err().contains("no says string"));
        for nowhere in ["first = \"--nowhere\"", "first = 3"] {
            let astray = format!("{ONE}{nowhere}\n");
            assert!(parse(&astray).unwrap_err().contains("no part of the VM"));
        }
        assert!(parse("").unwrap_err().contains("no [[bug]] entries"));
    }

    #[test]
    fn a_bug_is_caught_only_when_the_vm_test_fails_the_way_the_list_says() {
        let says = "when bach let the sleep go ahead";
        let right = "vm-guest: passed\nxtask: the VM test failed: vm-guest: failed: when bach let the sleep go ahead: lit: [\"Virtual-2\"], wanted: []\n";
        let other =
            "xtask: the VM test failed: vm-guest: failed: bach did not find the stand-in logind\n";
        let broken = "error: could not compile `bach-core`\nwhen bach let the sleep go ahead\n";
        assert_eq!(verdict(false, right, says), Verdict::Caught);
        assert_eq!(verdict(false, other, says), Verdict::FailedAnotherWay);
        assert_eq!(verdict(false, broken, says), Verdict::FailedAnotherWay);
        assert_eq!(verdict(false, "", says), Verdict::FailedAnotherWay);
        assert_eq!(verdict(true, right, says), Verdict::Missed);
    }

    #[test]
    fn only_a_caught_bug_is_no_complaint() {
        let bug = parse(ONE).unwrap().remove(0);
        let judged = |passed, output: &str| judge(&bug, Ok((passed, output.to_string())));
        let caught = format!("{FAILED}{}", bug.says);
        assert_eq!(judged(false, &caught), Answer::Caught("caught".to_string()));
        let missed = judged(true, "");
        assert!(matches!(missed, Answer::NotNoticed(why) if why.contains("passes with it")));
        let Answer::None(other) = judged(false, "the last line") else {
            panic!("it is no answer");
        };
        assert!(other.contains("did not say") && other.contains("the last line"));
        assert!(other.contains("it said \"nothing\""));
        let long = format!("{FAILED}why it failed\n{}", "a line of Bach\n".repeat(50));
        let other = judged(false, &long);
        assert!(
            matches!(&other, Answer::None(why) if why.contains("it said \"why it failed\"")),
            "{other:?}"
        );
    }

    #[test]
    fn a_run_that_was_stopped_is_no_answer() {
        let bug = parse(ONE).unwrap().remove(0);
        let late = judge(&bug, Err("too late".to_string()));
        assert!(matches!(late, Answer::None(why) if why.ends_with("too late")));
    }

    fn shell(script: &str) -> Command {
        let mut program = Command::new("sh");
        program.args(["-c", script]);
        program
    }

    #[test]
    fn a_run_is_judged_by_how_it_ended_and_everything_it_said_is_kept() {
        let folder = std::env::temp_dir().join(format!("bach-plant-vm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let log = folder.join("log");
        let minute = Duration::from_secs(60);

        let mut failing = shell("echo said; echo complained >&2; echo \"$WORD in $PWD\"; exit 3");
        failing.env("WORD", "set").current_dir(&folder);
        let (passed, output) = logged(&failing, &log, "a test", minute).unwrap();
        assert!(!passed);
        let here = folder.canonicalize().unwrap();
        assert_eq!(
            output,
            format!("said\ncomplained\nset in {}\n", here.display())
        );

        let (passed, output) = logged(&shell("echo fine"), &log, "a test", minute).unwrap();
        assert!(passed);
        assert_eq!(output, "fine\n");

        let stuck = logged(
            &shell("echo before it hung; sleep 30"),
            &log,
            "a test",
            Duration::from_secs(2),
        )
        .unwrap_err();
        assert!(stuck.contains("did not end within"));
        assert!(stuck.ends_with("before it hung"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn every_listed_bug_can_be_planted_in_the_sources() {
        let root = crate::workspace_root();
        let bugs = load(&root).unwrap();
        assert!(!bugs.is_empty());
        for bug in &bugs {
            planted(&read(&root.join(&bug.file)).unwrap(), bug).unwrap();
        }
    }
}
