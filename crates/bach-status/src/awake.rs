use std::collections::BTreeSet;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::line::{About, Line, OfTheLock, Said};

const TOLD: usize = 8;
const LETTERS: usize = 100;
const REASON: usize = 200;
const IN_SECONDS: u64 = 120;
const IN_MINUTES: u64 = 120 * 60;
const OVER_THE_BUS: &str = "apps that ask over D-Bus to keep the screens on";

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    Asks,
    CapturesAScreen,
    CapturesAWindow,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Holder {
    pub name: Option<String>,
    pub program: Option<String>,
    pub process: Option<i32>,
    pub why: Why,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum Unheard {
    NoListener(String),
    NoBus(String),
    Another {
        name: Option<String>,
        process: Option<i32>,
    },
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Lock,
    Screens,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Holding {
    pub now: BTreeSet<Holder>,
    pub out_of_sight: BTreeSet<Holder>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Overdue {
    pub what: What,
    pub after: Duration,
    pub by: BTreeSet<Holder>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    Key,
    Button,
    Motion,
    Scroll,
    Gesture,
    Lid,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct LastUse {
    pub ago: Duration,
    pub by: Option<(Touch, String)>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Awake {
    pub held: Option<(What, Holding)>,
    pub unheard: Option<Unheard>,
    pub overdue: Option<(Duration, Overdue)>,
    pub last_use: Option<LastUse>,
}

fn plain(name: &str) -> String {
    escaped(name, LETTERS)
}

fn escaped(text: &str, most: usize) -> String {
    let mut plain = String::new();
    for letter in text.chars().take(most) {
        match letter {
            '\'' | '"' => plain.push(letter),
            '`' => plain.push('\''),
            _ => plain.extend(letter.escape_debug()),
        }
    }
    plain
}

fn does(why: Why) -> &'static str {
    match why {
        Why::Asks => "asks to keep the screens on",
        Why::CapturesAScreen => "captures a screen",
        Why::CapturesAWindow => "captures a window",
    }
}

fn did(why: Why) -> &'static str {
    match why {
        Why::Asks => "asked to keep the screens on",
        Why::CapturesAScreen => "captured a screen",
        Why::CapturesAWindow => "captured a window",
    }
}

fn called(
    name: Option<&str>,
    program: Option<&str>,
    process: Option<i32>,
    nameless: &str,
) -> String {
    let name = name.map_or_else(|| nameless.to_string(), |name| format!("`{}`", plain(name)));
    let program = program.map(|program| format!("program `{}`", plain(program)));
    let process = process.map(|process| format!("process {process}"));
    let known: Vec<String> = program.into_iter().chain(process).collect();
    match known.is_empty() {
        true => name,
        false => format!("{name} ({})", known.join(", ")),
    }
}

pub fn another(name: Option<&str>, process: Option<i32>) -> String {
    called(name, None, process, "another program")
}

impl Holder {
    pub fn is_of(&self, other: &Holder) -> bool {
        let for_itself = self.program.is_none() && other.program.is_none();
        match (self.process, other.process) {
            (Some(one), Some(two)) if for_itself => one == two,
            _ => self == other,
        }
    }

    fn short(self) -> Holder {
        let cut = |name: String| name.chars().take(LETTERS).collect();
        Holder {
            name: self.name.map(cut),
            program: self.program.map(cut),
            ..self
        }
    }

    fn called(&self) -> String {
        called(
            self.name.as_deref(),
            self.program.as_deref(),
            self.process,
            "an app",
        )
    }
}

impl Unheard {
    pub fn shown(&self) -> String {
        match self {
            Unheard::NoListener(how) => {
                format!("{OVER_THE_BUS} are not heard: the program that listens for them {how}")
            }
            Unheard::NoBus(why) => {
                format!("{OVER_THE_BUS} are not heard: {}", escaped(why, REASON))
            }
            Unheard::Another { name, process } => {
                let who = another(name.as_deref(), *process);
                format!("{OVER_THE_BUS} are heard by {who} and not by Bach")
            }
        }
    }

    pub fn recorded(&self) -> String {
        match self {
            Unheard::NoListener(_) => self.shown(),
            Unheard::NoBus(_) => {
                format!("{OVER_THE_BUS} are not heard, because the session bus cannot be used")
            }
            Unheard::Another { .. } => {
                format!("{OVER_THE_BUS} are heard by another program and not by Bach")
            }
        }
    }
}

fn first(all: &BTreeSet<Holder>, shown: impl Fn(&Holder) -> String) -> Vec<String> {
    let mut first: Vec<String> = all.iter().take(TOLD).map(shown).collect();
    if all.len() > TOLD {
        first.push("others".to_string());
    }
    first
}

fn together(mut names: Vec<String>) -> String {
    let last = names.pop().unwrap_or_default();
    if names.is_empty() {
        last
    } else {
        format!("{} and {last}", names.join(", "))
    }
}

fn long(time: Duration) -> String {
    match time.as_secs() {
        seconds if seconds < IN_SECONDS => format!("{seconds} s"),
        seconds if seconds < IN_MINUTES => format!("{} minutes", seconds / 60),
        seconds => format!("{} hours", seconds / 3_600),
    }
}

fn minutes(time: Duration) -> String {
    match time.as_secs() / 60 {
        1 => "a minute".to_string(),
        minutes => format!("{minutes} minutes"),
    }
}

impl What {
    fn line(self, of_the_lock: OfTheLock, says: String) -> Line {
        let (about, label) = match self {
            What::Lock => (About::Lock(of_the_lock), "lock: "),
            What::Screens => (About::Rest, "screens: "),
        };
        Said::well(says).line(about, label)
    }
}

impl Holding {
    fn lines(&self, what: What) -> Vec<Line> {
        let held = match what {
            What::Lock => "held off by",
            What::Screens => "kept on by",
        };
        let now = first(&self.now, |holder| {
            format!("{}, which {}", holder.called(), does(holder.why))
        });
        let now = now.into_iter();
        let now = now.map(|holder| what.line(OfTheLock::HeldOff, format!("{held} {holder}")));
        let mut lines: Vec<Line> = now.collect();
        if !self.out_of_sight.is_empty() {
            let who = together(first(&self.out_of_sight, Holder::called));
            let would = match what {
                What::Lock => "would hold it off",
                What::Screens => "would keep them on",
            };
            let which = match self.out_of_sight.len() {
                1 => "its window is",
                _ => "their windows are",
            };
            let says = format!("{who} {would}, but {which} not in sight");
            lines.push(what.line(OfTheLock::Rest, says));
        }
        lines
    }
}

impl LastUse {
    fn said(&self) -> String {
        let ago = long(self.ago);
        let Some((touch, device)) = &self.by else {
            return format!("not since Bach started, {ago} ago");
        };
        let device = plain(device);
        let how = match touch {
            Touch::Key => format!("a key of `{device}`"),
            Touch::Button => format!("a button of `{device}`"),
            Touch::Motion => format!("`{device}` moved the pointer"),
            Touch::Scroll => format!("`{device}` scrolled"),
            Touch::Gesture => format!("a gesture on `{device}`"),
            Touch::Lid => "the lid was opened".to_string(),
        };
        format!("{ago} ago: {how}")
    }
}

impl Overdue {
    fn said(&self, because: Vec<String>) -> String {
        let stays = match self.what {
            What::Lock => "the session is not locked",
            What::Screens => "the screens stay on",
        };
        let (after, because) = (minutes(self.after), together(because));
        format!("nobody used the machine for {after} and {stays}, because {because}")
    }

    pub fn shown(&self) -> String {
        self.said(first(&self.by, |holder| {
            format!("{} {}", holder.called(), did(holder.why))
        }))
    }

    pub fn recorded(&self) -> String {
        let reasons: BTreeSet<Why> = self.by.iter().map(|holder| holder.why).collect();
        let reasons = reasons.into_iter();
        self.said(reasons.map(|why| format!("an app {}", did(why))).collect())
    }

    fn line(&self, ago: Duration) -> Line {
        let (ago, after) = (long(ago), minutes(self.after));
        let by = together(first(&self.by, Holder::called));
        let says = match self.what {
            What::Lock => {
                format!("{ago} ago it was due, after {after} without use, and {by} held it off")
            }
            What::Screens => format!(
                "{ago} ago they were due to go off, after {after} without use, and {by} kept them on"
            ),
        };
        self.what.line(OfTheLock::WasDue, says)
    }
}

impl Awake {
    pub(crate) fn shorten(&mut self) {
        let held = self.held.iter_mut();
        let held = held.flat_map(|(_, held)| [&mut held.now, &mut held.out_of_sight]);
        let overdue = self.overdue.iter_mut().map(|(_, overdue)| &mut overdue.by);
        for all in held.chain(overdue) {
            let first = std::mem::take(all).into_iter().take(TOLD + 1);
            *all = first.map(Holder::short).collect();
        }
    }

    pub(crate) fn lines(&self) -> Vec<Line> {
        let held = self.held.iter();
        let held = held.flat_map(|(what, holding)| holding.lines(*what));
        let unheard = self.unheard.iter().map(|unheard| {
            Said::well(unheard.shown()).line(About::ScreensHeldOverTheBus, "screens: ")
        });
        let overdue = self.overdue.iter().map(|(ago, overdue)| overdue.line(*ago));
        let last_use = self.last_use.iter();
        let last_use =
            last_use.map(|last| Said::well(last.said()).line(About::Rest, "last used: "));
        (held.chain(unheard).chain(overdue).chain(last_use)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(lines: &[Line]) -> Vec<String> {
        lines.iter().map(Line::shown).collect()
    }

    fn last_used(last: &LastUse) -> String {
        format!("last used: {}", last.said())
    }

    fn holder(name: &str, process: i32, why: Why) -> Holder {
        Holder {
            name: Some(name.to_string()),
            program: None,
            process: Some(process),
            why,
        }
    }

    fn all<const N: usize>(holders: [Holder; N]) -> BTreeSet<Holder> {
        holders.into_iter().collect()
    }

    #[test]
    fn each_app_that_holds_the_lock_off_has_a_line_that_says_why() {
        let holding = Holding {
            now: all([
                holder("obs", 812, Why::CapturesAScreen),
                holder("claude-desktop", 4711, Why::Asks),
                Holder {
                    name: None,
                    program: None,
                    process: Some(5),
                    why: Why::CapturesAWindow,
                },
            ]),
            ..Holding::default()
        };
        assert_eq!(
            shown(&holding.lines(What::Lock)),
            [
                "lock: held off by an app (process 5), which captures a window",
                "lock: held off by `claude-desktop` (process 4711), which asks to keep the screens on",
                "lock: held off by `obs` (process 812), which captures a screen",
            ]
        );
        assert_eq!(
            shown(&holding.lines(What::Screens))[1],
            "screens: kept on by `claude-desktop` (process 4711), which asks to keep the screens on"
        );
        assert!(Holding::default().lines(What::Lock).is_empty());
    }

    #[test]
    fn an_app_whose_window_is_out_of_sight_is_told_as_one_that_would_hold() {
        let mut hidden = Holding {
            out_of_sight: all([holder("google-chrome", 7, Why::Asks)]),
            ..Holding::default()
        };
        assert_eq!(
            shown(&hidden.lines(What::Lock)),
            ["lock: `google-chrome` (process 7) would hold it off, but its window is not in sight"]
        );
        hidden.out_of_sight.insert(holder("mpv", 9, Why::Asks));
        assert_eq!(
            shown(&hidden.lines(What::Screens)),
            [
                "screens: `google-chrome` (process 7) and `mpv` (process 9) would keep them on, but their windows are not in sight"
            ]
        );
    }

    #[test]
    fn at_most_eight_apps_are_named() {
        let many: BTreeSet<Holder> = (10..21)
            .map(|process| holder("mpv", process, Why::Asks))
            .collect();
        let holding = Holding {
            now: many.clone(),
            out_of_sight: many,
        };
        let lines = shown(&holding.lines(What::Lock));
        assert_eq!(lines.len(), 10);
        assert_eq!(lines[8], "lock: held off by others");
        assert!(lines[9].contains("`mpv` (process 17) and others would hold it off"));
        assert!(!lines[9].contains("(process 18)"));
    }

    #[test]
    fn a_name_can_neither_begin_a_line_nor_end_its_quotes_nor_grow_without_limit() {
        let bad = holder("a\nlock: open\u{1b}[2J`b`", 3, Why::Asks);
        assert_eq!(
            bad.called(),
            "`a\\nlock: open\\u{1b}[2J'b'` (process 3)".to_string()
        );
        let long = holder(&"x".repeat(5_000), 3, Why::Asks);
        assert_eq!(long.called().len(), LETTERS + "`` (process 3)".len());
        assert_eq!(
            holder("Ada's \"player\"", 3, Why::Asks).called(),
            "`Ada's \"player\"` (process 3)"
        );
    }

    #[test]
    fn an_app_that_asks_through_another_program_is_named_with_that_program() {
        let through = |name: Option<&str>| Holder {
            name: name.map(str::to_string),
            program: Some("xdg-desktop-portal-gtk".to_string()),
            process: Some(812),
            why: Why::Asks,
        };
        let one = through(Some("org.example.Call"));
        assert_eq!(
            one.called(),
            "`org.example.Call` (program `xdg-desktop-portal-gtk`, process 812)"
        );
        assert_eq!(
            through(None).called(),
            "an app (program `xdg-desktop-portal-gtk`, process 812)"
        );
        assert!(one.is_of(&one));
        assert!(!one.is_of(&through(Some("org.example.Film"))));
        assert!(!one.is_of(&holder("org.example.Call", 812, Why::Asks)));
        assert!(holder("chrome", 7, Why::Asks).is_of(&holder("Google Chrome", 7, Why::Asks)));
    }

    #[test]
    fn the_status_says_when_bach_does_not_hear_the_apps_that_ask_over_d_bus() {
        let told = |unheard: Unheard| {
            let line = format!("screens: {}", unheard.shown());
            for held in [None, Some((What::Lock, Holding::default()))] {
                let awake = Awake {
                    held,
                    unheard: Some(unheard.clone()),
                    last_use: Some(LastUse {
                        ago: Duration::from_secs(3),
                        by: None,
                    }),
                    ..Awake::default()
                };
                let lines = shown(&awake.lines());
                assert_eq!(lines.len(), 2);
                assert_eq!(lines[0], line);
            }
            (line, unheard.recorded())
        };
        let apps = "apps that ask over D-Bus to keep the screens on";
        let (shown, recorded) = told(Unheard::NoListener("ended: it was killed".to_string()));
        assert_eq!(
            shown,
            format!(
                "screens: {apps} are not heard: the program that listens for them ended: it was killed"
            )
        );
        assert_eq!(format!("screens: {recorded}"), shown);
        let (shown, recorded) = told(Unheard::NoBus("a\nb `c`\u{1b}".to_string()));
        assert_eq!(
            shown,
            format!("screens: {apps} are not heard: a\\nb 'c'\\u{{1b}}")
        );
        assert_eq!(
            recorded,
            format!("{apps} are not heard, because the session bus cannot be used")
        );
        let (shown, recorded) = told(Unheard::Another {
            name: Some("hypridle".to_string()),
            process: Some(4711),
        });
        assert_eq!(
            shown,
            format!("screens: {apps} are heard by `hypridle` (process 4711) and not by Bach")
        );
        assert_eq!(
            recorded,
            format!("{apps} are heard by another program and not by Bach")
        );
        let long = Unheard::NoBus("x".repeat(5_000)).shown();
        assert_eq!(long.len(), format!("{apps} are not heard: ").len() + REASON);
    }

    #[test]
    fn the_last_use_says_when_it_was_and_which_device_made_it() {
        let used = |ago: u64, touch: Touch| LastUse {
            ago: Duration::from_secs(ago),
            by: Some((touch, "MX Master\n3".to_string())),
        };
        assert_eq!(
            last_used(&used(3, Touch::Key)),
            "last used: 3 s ago: a key of `MX Master\\n3`"
        );
        assert_eq!(
            last_used(&used(119, Touch::Button)),
            "last used: 119 s ago: a button of `MX Master\\n3`"
        );
        assert_eq!(
            last_used(&used(120, Touch::Motion)),
            "last used: 2 minutes ago: `MX Master\\n3` moved the pointer"
        );
        assert_eq!(
            last_used(&used(7_199, Touch::Scroll)),
            "last used: 119 minutes ago: `MX Master\\n3` scrolled"
        );
        assert_eq!(
            last_used(&used(7_200, Touch::Gesture)),
            "last used: 2 hours ago: a gesture on `MX Master\\n3`"
        );
        assert_eq!(
            last_used(&used(0, Touch::Lid)),
            "last used: 0 s ago: the lid was opened"
        );
        let never = LastUse {
            ago: Duration::from_secs(61),
            by: None,
        };
        assert_eq!(
            last_used(&never),
            "last used: not since Bach started, 61 s ago"
        );
    }

    #[test]
    fn what_kept_the_session_open_is_recorded_without_a_name() {
        let overdue = |what, seconds| Overdue {
            what,
            after: Duration::from_secs(seconds),
            by: all([
                holder("claude-desktop", 4711, Why::Asks),
                holder("mpv", 9, Why::Asks),
                holder("obs", 812, Why::CapturesAScreen),
            ]),
        };
        let lock = overdue(What::Lock, 60);
        assert_eq!(
            lock.shown(),
            "nobody used the machine for a minute and the session is not locked, because `claude-desktop` (process 4711) asked to keep the screens on, `mpv` (process 9) asked to keep the screens on and `obs` (process 812) captured a screen"
        );
        assert_eq!(
            lock.recorded(),
            "nobody used the machine for a minute and the session is not locked, because an app asked to keep the screens on and an app captured a screen"
        );
        let screens = overdue(What::Screens, 600);
        assert!(
            screens
                .recorded()
                .starts_with("nobody used the machine for 10 minutes and the screens stay on, ")
        );
        let told = |overdue| {
            let awake = Awake {
                overdue: Some((Duration::from_secs(300), overdue)),
                ..Awake::default()
            };
            shown(&awake.lines())
        };
        assert_eq!(
            told(lock),
            [
                "lock: 5 minutes ago it was due, after a minute without use, and `claude-desktop` (process 4711), `mpv` (process 9) and `obs` (process 812) held it off"
            ]
        );
        assert_eq!(
            told(screens),
            [
                "screens: 5 minutes ago they were due to go off, after 10 minutes without use, and `claude-desktop` (process 4711), `mpv` (process 9) and `obs` (process 812) kept them on"
            ]
        );
        assert!(Awake::default().lines().is_empty());
    }
}
