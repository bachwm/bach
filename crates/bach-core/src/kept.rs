use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use bach_config::{MAX_MAIN_SCREENS, MAX_PROFILE_OUTPUTS, MAX_PROFILES, profile_name_fits};
use bach_model::{COMMANDED, DrawingArea, Point, Rect, Setting, Size, Turn};

use crate::adapter::driver::{setting_as_written, turn_as_written};
use crate::adapter::{Saved, laid_over, wish_settings, wishing};
use crate::control;
use crate::remembered::{Keeper, Unusable, hex, unhex};
use crate::settings::{SUM_OF_NOTHING, locked, replace, slurp_own, sum};

const HEADING: &str = "bach changes kept with bachctl, format 1";
const HEADING_WITH_PROFILES: &str = "bach changes kept with bachctl, format 2";
const HEADING_WITH_SAVED: &str = "bach changes kept with bachctl, format 3";
const HEADING_WITH_MAIN: &str = "bach changes kept with bachctl, format 4";
const HEADING_WITH_TABLET: &str = "bach changes kept with bachctl, format 5";
const IN_PROFILE: &str = "in";
const SAVED: &str = "saved";
const MAIN: &str = "main";
const MONITOR: &str = "monitor";
const GIVES: &str = "gives";
const PICKED: &str = "picked";
const TABLET: &str = "tablet";
const TURNED: &str = "turned";
const NO_PROFILE: &str = "-";
pub const PICKS_KEPT: usize = 64;
const PICKED_MONITORS: usize = 64;
pub const RECORD_BYTES: usize = 16 * 1024 * 1024;
pub const NOT_KEPT_IN_TIME: &str = "the last write of the changes kept with bachctl did not finish within 2 seconds of the stop; the last change may not have been written down";
const LINES: usize = COMMANDED * 8;

pub type Changes = Vec<(String, Setting)>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    pub without: Changes,
    pub within: BTreeMap<String, Changes>,
    pub saved: Vec<Saved>,
    pub picks: Vec<Pick>,
    pub tablet: Tablet,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tablet {
    pub turned: Turn,
    pub draws_on: Option<DrawsOn>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawsOn {
    pub monitor: String,
    pub area: Option<DrawingArea>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub monitors: Vec<String>,
    pub profile: Option<String>,
}

impl Kept {
    pub fn put(&mut self, profile: Option<&str>, changes: Changes) {
        match profile {
            None => self.without = changes,
            Some(profile) if changes.is_empty() => {
                self.within.remove(profile);
            }
            Some(profile) => {
                self.within.insert(profile.to_string(), changes);
            }
        }
    }

    pub fn pick(&mut self, monitors: Vec<String>, profile: Option<String>) {
        self.picks.retain(|pick| pick.monitors != monitors);
        if monitors.len() > PICKED_MONITORS {
            return;
        }
        if self.picks.len() >= PICKS_KEPT {
            self.picks.remove(0);
        }
        self.picks.push(Pick { monitors, profile });
    }

    pub fn of(&self, profile: Option<&str>) -> Changes {
        match profile {
            None => self.without.clone(),
            Some(profile) => self.within.get(profile).cloned().unwrap_or_default(),
        }
    }
}

fn names_a_main_screen(kept: &Kept) -> bool {
    let changes = kept.within.values().flatten().chain(&kept.without);
    let mut settings = changes.map(|(_, setting)| setting);
    settings.any(|setting| *setting == Setting::Main)
        || kept.saved.iter().any(|saved| !saved.main.is_empty())
}

fn heading(kept: &Kept) -> &'static str {
    if kept.tablet != Tablet::default() {
        return HEADING_WITH_TABLET;
    }
    if names_a_main_screen(kept) {
        return HEADING_WITH_MAIN;
    }
    match (
        kept.within.is_empty(),
        kept.saved.is_empty() && kept.picks.is_empty(),
    ) {
        (_, false) => HEADING_WITH_SAVED,
        (false, true) => HEADING_WITH_PROFILES,
        (true, true) => HEADING,
    }
}

pub fn encode(kept: &Kept) -> Vec<u8> {
    let mut body = String::new();
    let mut write = |before: &str, name: &str, setting: &Setting| {
        let _ = writeln!(
            body,
            "{before}{} {}",
            hex(name.as_bytes()),
            setting_as_written(setting)
        );
    };
    for (name, setting) in kept.without.iter().take(LINES) {
        write("", name, setting);
    }
    for (profile, changes) in &kept.within {
        let before = format!("{IN_PROFILE} {} ", hex(profile.as_bytes()));
        for (name, setting) in changes.iter().take(LINES) {
            write(&before, name, setting);
        }
    }
    for saved in kept.saved.iter().take(MAX_PROFILES) {
        let _ = writeln!(body, "{SAVED} {}", hex(saved.name.as_bytes()));
        if !saved.main.is_empty() {
            body.push_str(MAIN);
            for name in saved.main.iter().take(MAX_MAIN_SCREENS) {
                let _ = write!(body, " {}", hex(name.as_bytes()));
            }
            body.push('\n');
        }
        for wish in saved.wishes.iter().take(MAX_PROFILE_OUTPUTS) {
            let _ = writeln!(body, "{MONITOR} {}", hex(wish.name.as_bytes()));
            for setting in wish_settings(wish) {
                let _ = writeln!(body, "{GIVES} {}", setting_as_written(&setting));
            }
        }
    }
    for pick in kept.picks.iter().take(PICKS_KEPT) {
        let named = pick
            .profile
            .as_ref()
            .map_or_else(|| NO_PROFILE.to_string(), |name| hex(name.as_bytes()));
        let _ = write!(body, "{PICKED} {named}");
        for monitor in pick.monitors.iter().take(PICKED_MONITORS) {
            let _ = write!(body, " {}", hex(monitor.as_bytes()));
        }
        body.push('\n');
    }
    if let Some(turned) = turn_as_written(kept.tablet.turned) {
        let _ = writeln!(body, "{TABLET} {TURNED} {turned}");
    }
    if let Some(DrawsOn { monitor, area }) = &kept.tablet.draws_on {
        let _ = write!(body, "{TABLET} {}", hex(monitor.as_bytes()));
        if let Some(area) = area {
            let (Rect { at, size }, of) = (area.rect(), area.of());
            let _ = write!(body, " {} {}", at.x, at.y);
            for size in [size, of] {
                let _ = write!(body, " {} {}", size.width, size.height);
            }
        }
        body.push('\n');
    }
    let heading = heading(kept);
    let length = format!("{}", body.len());
    let mut record = format!(
        "{heading}\n{length} {:016x}\n",
        checked(&length, body.as_bytes())
    )
    .into_bytes();
    record.extend_from_slice(body.as_bytes());
    record
}

fn checked(length: &str, body: &[u8]) -> u64 {
    sum(sum(SUM_OF_NOTHING, length.as_bytes()), body)
}

fn named(word: &str) -> Option<String> {
    String::from_utf8(unhex(word)?)
        .ok()
        .filter(|name| !name.is_empty())
}

fn drawing_area(words: &[&str]) -> Option<DrawingArea> {
    let numbers: Vec<u32> = words
        .iter()
        .map(|word| word.parse().ok())
        .collect::<Option<_>>()?;
    let [x, y, width, height, of_width, of_height] = numbers.as_slice() else {
        return None;
    };
    let rect = Rect {
        at: Point {
            x: i32::try_from(*x).ok()?,
            y: i32::try_from(*y).ok()?,
        },
        size: Size {
            width: *width,
            height: *height,
        },
    };
    let of = Size {
        width: *of_width,
        height: *of_height,
    };
    DrawingArea::new(rect, of)
}

fn begins_with_a_word(kept: &mut Kept, line: &str) -> Option<bool> {
    let words: Vec<&str> = line.split(' ').collect();
    match words.as_slice() {
        [SAVED, name] => kept.saved.push(Saved {
            name: named(name).filter(|name| profile_name_fits(name))?,
            main: Vec::new(),
            wishes: Vec::new(),
        }),
        [MAIN, names @ ..] => {
            kept.saved.last_mut()?.main = names
                .iter()
                .map(|word| named(word))
                .collect::<Option<_>>()?;
        }
        [MONITOR, name] => {
            let wish = wishing(&named(name)?);
            kept.saved.last_mut()?.wishes.push(wish);
        }
        [GIVES, setting @ ..] => {
            let setting = control::setting(setting).ok()?;
            let wish = kept.saved.last_mut()?.wishes.last_mut()?;
            let given = [(wish.name.as_str(), &setting)];
            *wish = laid_over(std::slice::from_ref(wish), given).pop()?;
        }
        [PICKED, profile, monitors @ ..] => kept.picks.push(Pick {
            monitors: monitors
                .iter()
                .map(|word| named(word))
                .collect::<Option<_>>()?,
            profile: match *profile {
                NO_PROFILE => None,
                name => Some(named(name)?),
            },
        }),
        [TABLET, TURNED, turned] => kept.tablet.turned = control::turn(turned)?,
        [TABLET, monitor, area @ ..] => {
            kept.tablet.draws_on = Some(DrawsOn {
                monitor: named(monitor)?,
                area: match area {
                    [] => None,
                    words => Some(drawing_area(words)?),
                },
            });
        }
        _ => return Some(false),
    }
    Some(true)
}

fn line(text: &str) -> Option<(Option<String>, (String, Setting))> {
    let mut words = text.split(' ').peekable();
    let profile = match words.next_if_eq(&IN_PROFILE) {
        Some(_) => Some(named(words.next()?)?),
        None => None,
    };
    let name = named(words.next()?)?;
    let rest: Vec<&str> = words.collect();
    let setting = control::setting(&rest).ok()?;
    Some((profile, (name, setting)))
}

pub fn decode(record: &[u8]) -> Option<Kept> {
    if record.len() > RECORD_BYTES {
        return None;
    }
    let mut parts = record.splitn(3, |byte| *byte == b'\n');
    let heading = parts.next()?;
    let numbers = std::str::from_utf8(parts.next()?).ok()?;
    let body = parts.next()?;
    let known = [
        HEADING,
        HEADING_WITH_PROFILES,
        HEADING_WITH_SAVED,
        HEADING_WITH_MAIN,
        HEADING_WITH_TABLET,
    ];
    if !known.iter().any(|known| known.as_bytes() == heading) {
        return None;
    }
    let (length, expected) = numbers.split_once(' ')?;
    let expected = u64::from_str_radix(expected, 16).ok()?;
    if length.parse() != Ok(body.len()) || checked(length, body) != expected {
        return None;
    }
    let body = std::str::from_utf8(body).ok()?;
    let mut kept = Kept::default();
    for text in body.split_terminator('\n') {
        if begins_with_a_word(&mut kept, text)? {
            continue;
        }
        let (profile, change) = line(text)?;
        match profile {
            None => kept.without.push(change),
            Some(profile) => kept.within.entry(profile).or_default().push(change),
        }
    }
    (encode(&kept) == record).then_some(kept)
}

pub fn read(path: &Path) -> Result<Kept, Unusable> {
    let shown = path.display();
    match slurp_own(path, RECORD_BYTES) {
        Ok(None) => Ok(Kept::default()),
        Ok(Some(record)) => decode(&record).ok_or_else(|| {
            Unusable::Damaged(format!(
                "the changes kept with bachctl cannot be read from {shown} (it is damaged or of another format); starting without them"
            ))
        }),
        Err(error) => Err(Unusable::Unreadable(format!(
            "the changes kept with bachctl cannot be read from {shown} ({error}); starting without them, and leaving the file as it is in this run"
        ))),
    }
}

pub fn keeper(path: PathBuf, new: PathBuf, lock: PathBuf) -> Result<Keeper, String> {
    Keeper::start_named(
        "bach-kept-changes",
        "cannot keep the changes made with bachctl",
        move |record: &Vec<u8>| {
            let _held = locked(&lock).map_err(|error| error.to_string())?;
            replace(&path, &new, record).map_err(|error| error.to_string())
        },
    )
}

#[cfg(test)]
mod tests;
