use std::collections::BTreeSet;

use crate::Layout;
use crate::geometry::Rect;
use crate::names::cleaned;
use crate::pads::is_a_name;
use crate::places::Whose;
use crate::rules::Spot;
use crate::strip::WIDTH_RANGE;

pub const HEADER: &str = "bach-wm note 1";
pub const NOTE_MOST: usize = 64 * 1024;
pub const NOTE_PART: usize = 4000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Screen {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) identity: Option<String>,
}

impl Screen {
    fn written(&self) -> String {
        match &self.identity {
            Some(identity) => format!("{} {} {identity}", self.x, self.y),
            None => format!("{} {}", self.x, self.y),
        }
    }

    fn read(words: &[&str]) -> Option<Screen> {
        Some(Screen {
            x: words.first()?.parse().ok()?,
            y: words.get(1)?.parse().ok()?,
            identity: rest(words.get(2..)?),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Kept {
    pub(crate) number: u32,
    pub(crate) screen: Option<Screen>,
    pub(crate) home: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) by_hand: bool,
    pub(crate) front: bool,
    pub(crate) layout: Option<Layout>,
    pub(crate) share: Option<i32>,
    pub(crate) eye: (i32, Option<u64>),
    pub(crate) middle: Option<u64>,
    pub(crate) tree: Vec<String>,
    pub(crate) floats: Vec<(u64, Option<Rect>)>,
    pub(crate) history: Vec<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Flags {
    pub(crate) maximized: bool,
    pub(crate) fake_fullscreen: bool,
    pub(crate) fullscreen: bool,
    pub(crate) pinned: bool,
    pub(crate) pin_waits: bool,
    pub(crate) chosen: bool,
    pub(crate) at_startup: bool,
    pub(crate) swallows: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub(crate) focus: Option<Screen>,
    pub(crate) left_in: Option<u32>,
    pub(crate) adrift: Vec<u32>,
    pub(crate) previous: Option<u32>,
    pub(crate) passing: bool,
    pub(crate) shown: Vec<(u32, Screen)>,
    pub(crate) before: Vec<(u32, Screen)>,
    pub(crate) workspaces: Vec<Kept>,
    pub(crate) flags: Vec<(u64, Flags)>,
    pub(crate) pins: Vec<(u64, String)>,
    pub(crate) spots: Vec<(u64, Spot)>,
    pub(crate) remembered: Vec<(u64, Whose)>,
    pub(crate) pads: Vec<(u64, String)>,
    pub(crate) shares: Vec<(u64, i32)>,
    pub(crate) stowed: Vec<(u64, Option<Rect>)>,
    pub(crate) used: Vec<u64>,
    pub(crate) behind: Vec<(u64, u64)>,
}

fn layout_word(layout: Option<Layout>) -> &'static str {
    match layout {
        Some(Layout::Dwindle) => "dwindle",
        Some(Layout::Master) => "master",
        Some(Layout::Scrolling) => "scrolling",
        None => "-",
    }
}

fn numbered(args: &[&str]) -> Option<u32> {
    let number = args.first()?.parse().ok()?;
    (1..=crate::MAX_WORKSPACE)
        .contains(&number)
        .then_some(number)
}

fn rest(words: &[&str]) -> Option<String> {
    let joined = words.join(" ");
    (!joined.is_empty()).then_some(joined)
}

fn named(line: &str) -> Option<(u32, &str)> {
    let (number, name) = line.split_once(' ')?;
    Some((number.parse().ok()?, name))
}

fn remembered(text: &str) -> Option<(u64, Whose)> {
    let (window, whose) = text.split_once(' ')?;
    Some((window.parse().ok()?, Whose::read(whose)?))
}

fn latest_first(words: &[&str]) -> Option<Vec<u64>> {
    let told = words
        .iter()
        .map(|word| word.parse().ok())
        .collect::<Option<Vec<u64>>>()?;
    let mut windows = Vec::new();
    for window in told.into_iter().rev() {
        if !windows.contains(&window) {
            windows.push(window);
        }
    }
    Some(windows)
}

impl Snapshot {
    pub(crate) fn write(&self) -> String {
        let mut lines = vec![HEADER.to_string()];
        if let Some(focus) = &self.focus {
            lines.push(format!("focus {}", focus.written()));
        }
        if let Some(number) = self.left_in {
            lines.push(format!("left {number}"));
        }
        for number in &self.adrift {
            lines.push(format!("adrift {number}"));
        }
        if let Some(number) = self.previous {
            lines.push(format!("previous {number}"));
        }
        if self.passing {
            lines.push("passing".to_string());
        }
        for (number, screen) in &self.shown {
            lines.push(format!("output {number} {}", screen.written()));
        }
        for (number, screen) in &self.before {
            lines.push(format!("before {number} {}", screen.written()));
        }
        for kept in &self.workspaces {
            let share = kept
                .share
                .map_or("-".to_string(), |share| share.to_string());
            let mut line = format!(
                "workspace {} {} {share}",
                kept.number,
                layout_word(kept.layout)
            );
            if let Some(screen) = &kept.screen {
                line.push(' ');
                line.push_str(&screen.written());
            }
            lines.push(line);
            if let Some(home) = &kept.home {
                lines.push(format!("home {} {home}", kept.number));
            }
            if let Some(name) = &kept.name {
                lines.push(format!("name {} {name}", kept.number));
            }
            if kept.by_hand {
                lines.push(format!("hand {}", kept.number));
            }
            if kept.front {
                lines.push(format!("front {}", kept.number));
            }
            if !kept.tree.is_empty() {
                lines.push(format!("tree {} {}", kept.number, kept.tree.join(" ")));
            }
            match kept.eye {
                (0, None) => {}
                (at, None) => lines.push(format!("eye {} {at}", kept.number)),
                (at, Some(on)) => lines.push(format!("eye {} {at} {on}", kept.number)),
            }
            if let Some(middle) = kept.middle {
                lines.push(format!("middle {} {middle}", kept.number));
            }
            for (window, rect) in &kept.floats {
                lines.push(match rect {
                    Some(rect) => format!(
                        "float {} {window} {} {} {} {}",
                        kept.number, rect.x, rect.y, rect.width, rect.height
                    ),
                    None => format!("float {} {window}", kept.number),
                });
            }
            if !kept.history.is_empty() {
                let history: Vec<String> = kept.history.iter().map(u64::to_string).collect();
                lines.push(format!("history {} {}", kept.number, history.join(" ")));
            }
        }
        for (window, flags) in &self.flags {
            let mut line = format!("window {window}");
            for (on, word) in [
                (flags.maximized, "maximized"),
                (flags.fake_fullscreen, "fake-fullscreen"),
                (flags.fullscreen, "fullscreen"),
                (flags.pinned, "pinned"),
                (flags.pin_waits, "pin-waits"),
                (flags.chosen, "chosen"),
                (flags.at_startup, "at-startup"),
                (flags.swallows, "swallows"),
            ] {
                if on {
                    line.push(' ');
                    line.push_str(word);
                }
            }
            lines.push(line);
        }
        for (window, home) in &self.pins {
            lines.push(format!("pin {window} {home}"));
        }
        for (window, spot) in &self.spots {
            lines.push(format!("spot {window} {}", spot.written()));
        }
        for (window, whose) in &self.remembered {
            lines.push(format!("remember {window} {}", whose.written()));
        }
        for (window, share) in &self.shares {
            lines.push(format!("width {window} {share}"));
        }
        for (window, pad) in &self.pads {
            lines.push(format!("pad {window} {pad}"));
        }
        for (window, rect) in &self.stowed {
            lines.push(match rect {
                Some(rect) => format!(
                    "stowed {window} {} {} {} {}",
                    rect.x, rect.y, rect.width, rect.height
                ),
                None => format!("stowed {window}"),
            });
        }
        for (window, front) in &self.behind {
            lines.push(format!("behind {window} {front}"));
        }
        if !self.used.is_empty() {
            let used: Vec<String> = self.used.iter().rev().map(u64::to_string).collect();
            lines.push(format!("used {}", used.join(" ")));
        }
        let mut text = lines.join("\n");
        text.push('\n');
        text
    }

    pub(crate) fn read(text: &str) -> Option<Snapshot> {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) || text.len() > NOTE_MOST {
            return None;
        }
        let mut snapshot = Snapshot::default();
        for line in lines {
            if let Some(remembered) = line.strip_prefix("remember ").and_then(remembered) {
                snapshot.remembered.push(remembered);
                continue;
            }
            if let Some((number, name)) = line.strip_prefix("name ").and_then(named) {
                if let Some(kept) = snapshot.kept(number) {
                    kept.name = cleaned(name);
                }
                continue;
            }
            let words: Vec<&str> = line.split(' ').filter(|word| !word.is_empty()).collect();
            snapshot.take(&words);
        }
        Some(snapshot)
    }

    pub(crate) fn fronts_give_back(&mut self, open: &BTreeSet<u64>) {
        for (back, front) in std::mem::take(&mut self.behind) {
            if !open.contains(&back) || open.contains(&front) {
                self.behind.push((back, front));
                continue;
            }
            let flags = |window: u64| {
                let mut all = self.flags.iter();
                all.find(|(other, _)| *other == window)
                    .map(|(_, flags)| *flags)
                    .unwrap_or_default()
            };
            let (own, stood) = (flags(back), flags(front));
            let joined = Flags {
                fullscreen: own.fullscreen && stood.fullscreen,
                maximized: own.maximized && stood.maximized,
                chosen: true,
                pinned: stood.pinned,
                pin_waits: stood.pin_waits,
                ..own
            };
            self.flags
                .retain(|(window, _)| ![back, front].contains(window));
            self.flags.push((back, joined));
            let take_over = |window: &mut u64| {
                if *window == front {
                    *window = back;
                }
            };
            for kept in &mut self.workspaces {
                let mut of_the_split = 0;
                for word in &mut kept.tree {
                    if word == "s" {
                        of_the_split = 2;
                    } else if of_the_split > 0 {
                        of_the_split -= 1;
                    } else if word.parse() == Ok(front) {
                        *word = back.to_string();
                    }
                }
                kept.floats
                    .iter_mut()
                    .for_each(|(window, _)| take_over(window));
                kept.history.iter_mut().for_each(take_over);
                kept.eye.1.iter_mut().for_each(take_over);
                kept.middle.iter_mut().for_each(take_over);
            }
            self.used.retain(|window| *window != back);
            self.used.iter_mut().for_each(take_over);
            self.pins
                .iter_mut()
                .for_each(|(window, _)| take_over(window));
            self.spots
                .iter_mut()
                .for_each(|(window, _)| take_over(window));
            self.shares.retain(|(window, _)| *window != back);
            self.shares
                .iter_mut()
                .for_each(|(window, _)| take_over(window));
            self.pads
                .iter_mut()
                .for_each(|(window, _)| take_over(window));
            self.stowed
                .iter_mut()
                .for_each(|(window, _)| take_over(window));
        }
    }

    fn kept(&mut self, number: u32) -> Option<&mut Kept> {
        self.workspaces
            .iter_mut()
            .find(|kept| kept.number == number)
    }

    fn take(&mut self, words: &[&str]) -> Option<()> {
        let (first, args) = words.split_first()?;
        match *first {
            "focus" => self.focus = Some(Screen::read(args)?),
            "left" => self.left_in = Some(numbered(args)?),
            "adrift" => self.adrift.push(numbered(args)?),
            "before" => {
                let number = numbered(args)?;
                self.before.push((number, Screen::read(args.get(1..)?)?));
            }
            "used" => {
                self.used = latest_first(args)?;
            }
            "behind" => {
                let window = args.first()?.parse().ok()?;
                self.behind.push((window, args.get(1)?.parse().ok()?));
            }
            "previous" => self.previous = Some(numbered(args)?),
            "passing" => self.passing = true,
            "output" => {
                let number = numbered(args)?;
                self.shown.push((number, Screen::read(args.get(1..)?)?));
            }
            "workspace" => {
                let number = numbered(args)?;
                if self.kept(number).is_some() {
                    return None;
                }
                let layout = match *args.get(1)? {
                    "dwindle" => Some(Layout::Dwindle),
                    "master" => Some(Layout::Master),
                    "scrolling" => Some(Layout::Scrolling),
                    _ => None,
                };
                let share = args.get(2)?.parse().ok();
                self.workspaces.push(Kept {
                    number,
                    screen: match args.get(3..) {
                        Some([]) | None => None,
                        Some(words) => Some(Screen::read(words)?),
                    },
                    layout,
                    share,
                    ..Kept::default()
                });
            }
            "home" => {
                let number = args.first()?.parse().ok()?;
                self.kept(number)?.home = rest(args.get(1..)?);
            }
            "hand" => {
                let number = args.first()?.parse().ok()?;
                self.kept(number)?.by_hand = true;
            }
            "front" => {
                let number = args.first()?.parse().ok()?;
                self.kept(number)?.front = true;
            }
            "pin" => {
                let window = args.first()?.parse().ok()?;
                self.pins.push((window, rest(args.get(1..)?)?));
            }
            "pad" => {
                let window = args.first()?.parse().ok()?;
                let pad = rest(args.get(1..)?).unwrap_or_default();
                if !is_a_name(&pad) {
                    return None;
                }
                self.pads.push((window, pad));
            }
            "eye" => {
                let number = args.first()?.parse().ok()?;
                let at: i32 = args.get(1)?.parse().ok()?;
                let glanced = args.get(2).map(|word| word.parse());
                self.kept(number)?.eye = (at.max(0), glanced.transpose().ok()?);
            }
            "middle" => {
                let number = args.first()?.parse().ok()?;
                self.kept(number)?.middle = Some(args.get(1)?.parse().ok()?);
            }
            "width" => {
                let window = args.first()?.parse().ok()?;
                let share: i32 = args.get(1)?.parse().ok()?;
                let share = share.clamp(*WIDTH_RANGE.start(), *WIDTH_RANGE.end());
                self.shares.push((window, share));
            }
            "spot" => {
                let window = args.first()?.parse().ok()?;
                self.spots.push((window, Spot::read(args.get(1..)?)?));
            }
            "tree" => {
                let number = args.first()?.parse().ok()?;
                let kept = self.kept(number)?;
                kept.tree = args
                    .get(1..)?
                    .iter()
                    .map(|word| (*word).to_string())
                    .collect();
            }
            "float" => {
                let values: Vec<i64> = args
                    .iter()
                    .map(|word| word.parse::<i64>().ok())
                    .collect::<Option<Vec<i64>>>()?;
                let (number, window, rect) = match values.as_slice() {
                    [number, window] => (number, window, None),
                    [number, window, x, y, width, height] => (
                        number,
                        window,
                        Some(Rect::new(
                            i32::try_from(*x).ok()?,
                            i32::try_from(*y).ok()?,
                            i32::try_from(*width).ok()?,
                            i32::try_from(*height).ok()?,
                        )),
                    ),
                    _ => return None,
                };
                let window = u64::try_from(*window).ok()?;
                let kept = self.kept(u32::try_from(*number).ok()?)?;
                kept.floats.push((window, rect));
            }
            "stowed" => {
                let (window, rect) = args.split_first()?;
                let rect = match rect {
                    [] => None,
                    [x, y, width, height] => Some(Rect::new(
                        x.parse().ok()?,
                        y.parse().ok()?,
                        width.parse().ok()?,
                        height.parse().ok()?,
                    )),
                    _ => return None,
                };
                let rect = rect.filter(|rect| !rect.is_empty());
                self.stowed.push((window.parse().ok()?, rect));
            }
            "history" => {
                let number = args.first()?.parse().ok()?;
                let mut history = latest_first(args.get(1..)?)?;
                history.reverse();
                self.kept(number)?.history = history;
            }
            "window" => {
                let window = args.first()?.parse().ok()?;
                let mut flags = Flags::default();
                for word in args.get(1..)? {
                    match *word {
                        "maximized" => flags.maximized = true,
                        "fake-fullscreen" => flags.fake_fullscreen = true,
                        "fullscreen" => flags.fullscreen = true,
                        "pinned" => flags.pinned = true,
                        "pin-waits" => flags.pin_waits = true,
                        "chosen" => flags.chosen = true,
                        "at-startup" => flags.at_startup = true,
                        "swallows" => flags.swallows = true,
                        _ => {}
                    }
                }
                self.flags.push((window, flags));
            }
            _ => {}
        }
        Some(())
    }
}
