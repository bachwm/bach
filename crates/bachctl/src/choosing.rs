use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::json::Json;
use crate::{FIRST_VERSION, Talk, WAIT, within};

const WINDOWS: &str = "windows\n";
const LINES_LONGEST: u64 = 4 * 1024 * 1024;
const WINDOW: &str = "Window: ";
const MONITOR: &str = "Monitor: ";
pub const POINTING: &str = "slurp";
const PROMPT: &str = "Share: ";
const POINTED_MOST: u32 = 3;
const A_SCREEN: &str = "A screen";
const A_WINDOW: &str = "A window";
const THEMED: &str = "/usr/share/bach/desktop/themed";
const LISTS: [(&str, &[&str]); 7] = [
    ("rofi", &["-dmenu", "-i", "-p", PROMPT]),
    ("wofi", &["-d", "-i", "-n", "--prompt", PROMPT]),
    (
        THEMED,
        &[
            "fuzzel",
            "--config",
            "@fuzzel.ini",
            "-d",
            "-l",
            "10",
            "-p",
            PROMPT,
        ],
    ),
    ("fuzzel", &["-d", "-l", "10", "-p", PROMPT]),
    ("wmenu", &["-i", "-l", "10", "-p", PROMPT]),
    ("bemenu", &["-i", "-l", "10", "-p", PROMPT]),
    ("mew", &["-i", "-l", "10", "-p", PROMPT]),
];

pub fn lists() -> impl Iterator<Item = &'static str> {
    let programs = LISTS.iter().map(|(program, _)| *program);
    programs.filter(|program| *program != THEMED)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Area {
    x: i64,
    y: i64,
    width: i64,
    height: i64,
}

#[derive(Debug, PartialEq, Eq)]
enum Picked {
    One(String),
    Nothing,
    NoProgram,
}

type Seen = BTreeMap<String, Area>;
type Sees<'a> = &'a mut dyn FnMut() -> Seen;
type Runs<'a> = &'a mut dyn FnMut(&str, &[&str], &str) -> Result<Picked, String>;

fn identifier(line: &str) -> Option<&str> {
    let (_, named) = line.strip_prefix(WINDOW)?.rsplit_once('(')?;
    named.strip_suffix(')')
}

fn monitor(line: &str) -> Option<&str> {
    line.strip_prefix(MONITOR)?.split(' ').next()
}

fn seen_in(answer: &str) -> Option<Seen> {
    let answer = Json::read(answer)?;
    let mut seen = Seen::new();
    for window in answer.get("windows")?.list() {
        let named = window.get("identifier").and_then(Json::text);
        let area = window.get("seen").and_then(|area| {
            let part = |name: &str| area.get(name).and_then(Json::number);
            Some(Area {
                x: part("x")?,
                y: part("y")?,
                width: part("width")?,
                height: part("height")?,
            })
        });
        if let (Some(named), Some(area)) = (named, area) {
            seen.insert(named.to_string(), area);
        }
    }
    Some(seen)
}

fn seen_now(path: &Path) -> Result<Seen, String> {
    let owned = path.to_path_buf();
    let answer = within(path, WAIT, move || {
        Talk::begin(&owned, FIRST_VERSION)?.says(WINDOWS)
    })?;
    seen_in(&answer).ok_or_else(|| {
        format!(
            "Bach did not tell where the windows are: {}",
            answer.trim_end()
        )
    })
}

impl Area {
    fn size(self) -> i128 {
        i128::from(self.width).saturating_mul(self.height.into())
    }

    fn without(self, other: Area) -> impl Iterator<Item = Area> {
        let ends = |at: i64, long: i64| at.saturating_add(long);
        let (right, bottom) = (ends(self.x, self.width), ends(self.y, self.height));
        let inside = |at: i64, from: i64, to: i64| at.max(from).min(to);
        let left_of = inside(other.x, self.x, right);
        let right_of = inside(ends(other.x, other.width), left_of, right);
        let above = inside(other.y, self.y, bottom);
        let below = inside(ends(other.y, other.height), above, bottom);
        let parts = [
            (self.x, self.y, right, above),
            (self.x, above, left_of, below),
            (right_of, above, right, below),
            (self.x, below, right, bottom),
        ];
        let parts = parts.map(|(x, y, right, bottom)| Area {
            x,
            y,
            width: right.saturating_sub(x),
            height: bottom.saturating_sub(y),
        });
        parts
            .into_iter()
            .filter(|part| part.width > 0 && part.height > 0)
    }
}

fn in_reach(seen: &Seen) -> Vec<(&str, Area)> {
    let boxes = seen.iter().map(|(named, area)| (named.as_str(), *area));
    let mut boxes: Vec<(&str, Area)> = boxes.collect();
    boxes.sort_by_key(|(_, area)| std::cmp::Reverse(area.size()));
    let mut free: Vec<Area> = Vec::new();
    let mut reached = Vec::new();
    for (at, (named, area)) in boxes.iter().enumerate() {
        free.clear();
        free.push(*area);
        for (_, smaller) in boxes.iter().skip(at.saturating_add(1)) {
            free = free
                .iter()
                .flat_map(|part| part.without(*smaller))
                .collect();
        }
        if !free.is_empty() {
            reached.push((*named, *area));
        }
    }
    reached
}

fn listed(lines: &[&str], runs: Runs<'_>) -> Result<Option<String>, String> {
    let all: String = lines.iter().map(|line| format!("{line}\n")).collect();
    for (program, words) in LISTS {
        match runs(program, words, &all)? {
            Picked::One(line) if lines.contains(&line.as_str()) => return Ok(Some(line)),
            Picked::One(_) | Picked::Nothing => return Ok(None),
            Picked::NoProgram => {}
        }
    }
    let named: Vec<&str> = lists().collect();
    Err(format!(
        "found no program to choose with; install {POINTING} and one of {}",
        named.join(", ")
    ))
}

fn screen_chosen(lines: &[&str], runs: Runs<'_>) -> Result<Option<String>, String> {
    match runs(POINTING, &["-r", "-f", "%l", "-o"], "")? {
        Picked::One(named) => {
            let mut lines = lines.iter();
            let line = lines.find(|line| monitor(line) == Some(&named));
            line.map(|line| Some(line.to_string()))
                .ok_or_else(|| not_to_choose(&named))
        }
        Picked::Nothing => Ok(None),
        Picked::NoProgram => listed(lines, runs),
    }
}

fn not_to_choose(named: &str) -> String {
    format!("{POINTING} named {named:?}, which was not to choose")
}

fn window_chosen(lines: &[&str], sees: Sees<'_>, runs: Runs<'_>) -> Result<Option<String>, String> {
    for _ in 0..POINTED_MOST {
        let seen = sees();
        let reached = in_reach(&seen);
        let in_reach = |named: &str| reached.iter().any(|(one, _)| *one == named);
        let clicked = |line: &&&str| identifier(line).is_some_and(in_reach);
        let lines_in_reach = lines.iter().filter(clicked).count();
        if lines_in_reach == 0 {
            break;
        }
        let boxes: String = reached
            .iter()
            .map(|(named, at)| format!("{},{} {}x{} {named}\n", at.x, at.y, at.width, at.height))
            .collect();
        match runs(POINTING, &["-r", "-f", "%l"], &boxes)? {
            Picked::One(named) if !in_reach(&named) => return Err(not_to_choose(&named)),
            Picked::One(named) => {
                if sees() != seen {
                    continue;
                }
                let mut lines = lines.iter();
                match lines.find(|line| identifier(line) == Some(&named)) {
                    Some(line) => return Ok(Some(line.to_string())),
                    None => break,
                }
            }
            Picked::Nothing if lines_in_reach == lines.len() => return Ok(None),
            Picked::Nothing | Picked::NoProgram => break,
        }
    }
    listed(lines, runs)
}

fn chosen(lines: &[&str], sees: Sees<'_>, runs: Runs<'_>) -> Result<Option<String>, String> {
    let (screens, windows): (Vec<&str>, Vec<&str>) =
        lines.iter().partition(|line| monitor(line).is_some());
    let screen = if screens.is_empty() || windows.is_empty() {
        windows.is_empty()
    } else {
        match listed(&[A_SCREEN, A_WINDOW], runs)? {
            Some(kind) => kind == A_SCREEN,
            None => return Ok(None),
        }
    };
    if screen {
        screen_chosen(&screens, runs)
    } else {
        window_chosen(&windows, sees, runs)
    }
}

fn run(program: &str, words: &[&str], input: &str) -> Result<Picked, String> {
    let started = Command::new(program)
        .args(words)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn();
    let mut child = match started {
        Ok(child) => child,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Picked::NoProgram),
        Err(error) => return Err(format!("cannot run {program}: {error}")),
    };
    if let Some(mut to) = child.stdin.take() {
        match to.write_all(input.as_bytes()) {
            Err(error) if error.kind() != ErrorKind::BrokenPipe => {
                return Err(format!(
                    "cannot tell {program} what to choose from: {error}"
                ));
            }
            _ => {}
        }
    }
    let ended = child
        .wait_with_output()
        .map_err(|e| format!("cannot wait for {program}: {e}"))?;
    let said = String::from_utf8_lossy(&ended.stdout);
    let line = said.lines().next().unwrap_or_default();
    if !ended.status.success() || line.is_empty() {
        return Ok(Picked::Nothing);
    }
    Ok(Picked::One(line.to_string()))
}

pub fn choose(path: Result<std::path::PathBuf, String>) -> Result<String, String> {
    let mut asked = String::new();
    std::io::stdin()
        .take(LINES_LONGEST)
        .read_to_string(&mut asked)
        .map_err(|e| format!("cannot read what there is to choose from: {e}"))?;
    let lines: Vec<&str> = asked.lines().filter(|line| !line.is_empty()).collect();
    if lines.is_empty() {
        return Ok(String::new());
    }
    let mut sees = || {
        let seen = path.as_deref().map_err(String::clone).and_then(seen_now);
        seen.unwrap_or_else(|why| {
            eprintln!("bachctl: {why}");
            Seen::new()
        })
    };
    let chosen = chosen(&lines, &mut sees, &mut run)?;
    Ok(chosen.map_or_else(String::new, |line| format!("{line}\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTES: &str = "Window: Notes (draft) (6b-2)";
    const MAIL: &str = "Window: Mail (6b-1)";
    const SCREEN: &str = "Monitor: DP-1 Dell U2720Q";

    fn seen(named: &[&str]) -> Seen {
        let told: Vec<String> = named
            .iter()
            .zip(0..)
            .map(|(one, at)| {
                let x = at * 960 - 5;
                format!(
                    r#"{{"identifier":"{one}","title":"(","seen":{{"x":{x},"y":24,"width":960,"height":1056}}}}"#
                )
            })
            .collect();
        let hidden = r#"{"identifier":"9","seen":null}"#;
        let line = format!(r#"{{"windows":[{},{hidden}]}}"#, told.join(","));
        seen_in(&line).unwrap()
    }

    type Asked = Vec<(String, Vec<String>, String)>;

    fn tried(
        lines: &[&str],
        seen: &Seen,
        answers: &[(&str, Option<&str>)],
    ) -> (Result<Option<String>, String>, Asked) {
        tried_while(lines, &mut || seen.clone(), answers)
    }

    fn tried_while(
        lines: &[&str],
        sees: Sees<'_>,
        answers: &[(&str, Option<&str>)],
    ) -> (Result<Option<String>, String>, Asked) {
        let mut asked = Asked::new();
        let answer = chosen(lines, sees, &mut |program, words, input| {
            let words = words.iter().map(|word| word.to_string()).collect();
            asked.push((program.to_string(), words, input.to_string()));
            let mut answers = answers.iter();
            let known = answers.find(|(known, _)| *known == program);
            Ok(known.map_or(Picked::NoProgram, |(_, said)| {
                said.map_or(Picked::Nothing, |said| Picked::One(said.to_string()))
            }))
        });
        (answer, asked)
    }

    #[test]
    fn a_window_in_sight_is_picked_with_the_mouse() {
        let lines = [NOTES, MAIL];
        let (answer, asked) = tried(&lines, &seen(&["6b-2"]), &[("slurp", Some("6b-2"))]);
        assert_eq!(answer, Ok(Some(NOTES.to_string())));
        let [(_, words, input)] = &asked[..] else {
            panic!("{asked:?}");
        };
        assert_eq!(words, &["-r", "-f", "%l"]);
        assert_eq!(input, "-5,24 960x1056 6b-2\n");
    }

    #[test]
    fn a_screen_is_picked_with_the_mouse_as_the_portal_does_itself() {
        let (answer, asked) = tried(&[SCREEN], &Seen::new(), &[("slurp", Some("DP-1"))]);
        assert_eq!(answer, Ok(Some(SCREEN.to_string())));
        assert_eq!(asked[0].1, ["-r", "-f", "%l", "-o"]);
        let (cancelled, asked) = tried(&[SCREEN], &Seen::new(), &[("slurp", None)]);
        assert_eq!(cancelled, Ok(None));
        assert_eq!(asked.len(), 1);
    }

    #[test]
    fn a_screen_and_the_window_that_fills_it_can_each_be_chosen() {
        let lines = [SCREEN, NOTES];
        let full = seen(&["6b-2"]);
        let asks = |kind, points| {
            let answers = [("rofi", Some(kind)), ("slurp", Some(points))];
            let (answer, asked) = tried(&lines, &full, &answers);
            assert_eq!(asked[0].2, "A screen\nA window\n");
            (answer.unwrap().unwrap(), asked[1].clone())
        };
        let (screen, (_, words, boxes)) = asks("A screen", "DP-1");
        assert_eq!((screen.as_str(), boxes.as_str()), (SCREEN, ""));
        assert_eq!(words, ["-r", "-f", "%l", "-o"]);
        let (window, (_, words, boxes)) = asks("A window", "6b-2");
        assert_eq!(window, NOTES);
        assert_eq!(boxes, "-5,24 960x1056 6b-2\n");
        assert_eq!(words, ["-r", "-f", "%l"]);
        let (answer, asked) = tried(&lines, &full, &[("rofi", None)]);
        assert_eq!((answer, asked.len()), (Ok(None), 1));
        let (answer, _) = tried(&lines, &full, &[("slurp", Some("DP-1"))]);
        assert!(answer.is_err());
    }

    #[test]
    fn a_window_that_the_mouse_cannot_reach_among_smaller_ones_is_on_the_list() {
        let at = |x, width| Area {
            x,
            y: 0,
            width,
            height: 800,
        };
        let lines = ["Window: a (1)", "Window: b (2)", "Window: c (3)"];
        let named = |areas: [Area; 3]| -> Seen {
            let names = ["1", "2", "3"].map(String::from);
            names.into_iter().zip(areas).collect()
        };
        let tiled = named([at(0, 1000), at(0, 500), at(500, 500)]);
        assert_eq!(in_reach(&tiled), [("2", at(0, 500)), ("3", at(500, 500))]);
        let (answer, asked) = tried(&lines, &tiled, &[("slurp", None), ("rofi", Some(lines[0]))]);
        assert_eq!(answer, Ok(Some(lines[0].to_string())));
        assert_eq!(asked[0].2, "0,0 500x800 2\n500,0 500x800 3\n");
        let gap = named([at(0, 1000), at(0, 499), at(500, 500)]);
        assert_eq!(in_reach(&gap).len(), 3);
        assert_eq!(tried(&lines, &gap, &[("slurp", None)]).0, Ok(None));
    }

    #[test]
    fn windows_that_change_while_the_person_picks_are_pointed_at_anew() {
        let lines = [SCREEN, NOTES, MAIL];
        let one = |named: &str| seen(&[named]);
        let looks = std::cell::Cell::new(0);
        let at_each_look = |all: &[&str]| {
            let at = looks.replace(looks.get() + 1);
            one(all[at.min(all.len() - 1)])
        };
        let window = ("rofi", Some(A_WINDOW));

        let asked = std::cell::RefCell::new(Vec::new());
        let answer = chosen(
            &lines,
            &mut || at_each_look(&["6b-1", "6b-2"]),
            &mut |program, _, input| {
                asked.borrow_mut().push(input.to_string());
                let named = input.trim_end().rsplit(' ').next().unwrap_or_default();
                Ok(Picked::One(match program {
                    "rofi" => A_WINDOW.to_string(),
                    _ => named.to_string(),
                }))
            },
        );
        assert_eq!(answer, Ok(Some(NOTES.to_string())));
        let first = "-5,24 960x1056 6b-1\n";
        let then = "-5,24 960x1056 6b-2\n";
        assert_eq!(asked.borrow()[1..], [first, then]);

        let mut turn = false;
        let mut restless = || {
            turn = !turn;
            seen(if turn { &["6b-1"] } else { &["6b-1", "6b-2"] })
        };
        let picks = [window, ("slurp", Some("6b-1"))];
        let (answer, asked) = tried_while(&lines, &mut restless, &picks);
        assert_eq!(answer, Ok(None));
        let programs: Vec<&str> = asked.iter().map(|(program, ..)| program.as_str()).collect();
        assert_eq!(programs, ["rofi", "slurp", "slurp", "slurp", "rofi"]);
    }

    #[test]
    fn a_click_on_a_window_that_opened_since_the_portal_asked_opens_the_list() {
        let both = seen(&["6b-1", "6b-3"]);
        let picks = [("slurp", Some("6b-3")), ("rofi", Some(MAIL))];
        let (answer, asked) = tried(&[MAIL], &both, &picks);
        assert_eq!(answer, Ok(Some(MAIL.to_string())));
        assert_eq!(asked.len(), 2);
    }

    #[test]
    fn escape_opens_the_list_only_when_it_has_more_than_the_mouse_could_reach() {
        let lines = [NOTES, MAIL];
        let slurp = ("slurp", None);
        let all = seen(&["6b-1", "6b-2"]);
        assert_eq!(tried(&lines, &all, &[slurp]).0, Ok(None));
        let some = seen(&["6b-2"]);
        let (answer, asked) = tried(&lines, &some, &[slurp, ("rofi", Some(MAIL))]);
        assert_eq!(answer, Ok(Some(MAIL.to_string())));
        assert_eq!(asked[1].2, format!("{NOTES}\n{MAIL}\n"));
        let (answer, _) = tried(&lines, &some, &[slurp, ("rofi", None)]);
        assert_eq!(answer, Ok(None));
    }

    #[test]
    fn without_a_window_in_sight_or_a_program_to_point_with_the_list_opens_at_once() {
        let wofi = ("wofi", Some(MAIL));
        let (answer, asked) = tried(&[MAIL], &Seen::new(), &[("slurp", None), wofi]);
        assert_eq!(answer, Ok(Some(MAIL.to_string())));
        assert_eq!(asked[0].0, "rofi");
        let (answer, _) = tried(&[MAIL], &seen(&["6b-1"]), &[wofi]);
        assert_eq!(answer, Ok(Some(MAIL.to_string())));
        let (answer, _) = tried(&[MAIL], &Seen::new(), &[]);
        assert!(answer.unwrap_err().contains("install slurp"));
    }

    #[test]
    fn the_list_of_bach_desktop_wears_the_colours_of_the_theme() {
        let answers = [(THEMED, Some(MAIL)), ("fuzzel", None)];
        let (answer, asked) = tried(&[MAIL], &Seen::new(), &answers);
        assert_eq!(answer, Ok(Some(MAIL.to_string())));
        let (_, words, _) = asked.last().unwrap();
        assert_eq!(words[..3], ["fuzzel", "--config", "@fuzzel.ini"]);
        let without = [("fuzzel", Some(MAIL))];
        let (answer, _) = tried(&[MAIL], &Seen::new(), &without);
        assert_eq!(answer, Ok(Some(MAIL.to_string())));
        assert!(lists().all(|program| program != THEMED));
    }

    #[test]
    fn only_a_line_that_was_there_to_choose_is_chosen() {
        let other = [("rofi", Some("Window: Mine (1)"))];
        assert_eq!(tried(&[MAIL], &Seen::new(), &other).0, Ok(None));
        let other = [("slurp", Some("6b-1"))];
        let (answer, _) = tried(&[NOTES, MAIL], &seen(&["6b-2"]), &other);
        assert!(answer.is_err());
    }

    #[test]
    fn a_program_is_run_with_its_words_and_told_what_to_choose_from() {
        let ran = run(
            "sh",
            &["-c", "read -r one; echo \"$one $1\"", "sh", "b"],
            "a\n",
        );
        assert_eq!(ran, Ok(Picked::One("a b".to_string())));
        assert_eq!(
            run("sh", &["-c", "echo a; exit 1"], ""),
            Ok(Picked::Nothing)
        );
        assert_eq!(run("true", &[], &"a".repeat(200_000)), Ok(Picked::Nothing));
        assert_eq!(
            run("no-such-program-of-bach", &[], ""),
            Ok(Picked::NoProgram)
        );
    }
}
