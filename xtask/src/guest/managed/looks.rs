use std::fs;
use std::io::{BufRead, BufReader, Cursor};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

use super::{SEEN_WITHIN, UNMANAGED, in_control, this_program};
use crate::guest::{
    Ending, KEPT, NO_BUS, POLL, RUNTIME, SETTINGS_HOME, SETTLE, SHOTS, SOCKET, bachctl, ended,
    first_lit, forget_layouts, holds, listening, named, plug, say, session_told, shots_taken,
    write_settings,
};
use crate::scene::WINDOW;

mod passing;

const LOOKS_RUN: u64 = 360;
const STRAINED: &str = "effects: degraded";
const SEEN_UNDER_STRAIN_WITHIN: Duration = Duration::from_secs(120);
const UNDISTURBED: Duration = Duration::from_secs(12);
const INK: Rgb = [245, 214, 133];
const GROUND: Rgb = [26, 36, 66];
const NEVER_IN_CONTROL: &str = "version 1\nwindow-manager \"sleep\" \"60\"\n";
const STARTING: &str = "window manager: starting";
const SHOT: &str = "bach-screen-1.png";
pub const WM_SETTINGS: &str = "version 1\n\
    gaps outer=40\n\
    corners radius=24\n\
    border width=8 focused=\"#ff0000\" focused-to=\"#0000ff\" angle=0\n\
    shadow size=30 color=\"#000000\" strength=100 x=0 y=0\n\
    blur size=24\n";

type Rgb = [u8; 3];

pub struct Shot {
    width: usize,
    pixels: Vec<u8>,
}

struct Spot {
    at: (usize, usize),
    least: Rgb,
    most: Rgb,
    what: &'static str,
}

const fn spot(at: (usize, usize), least: Rgb, most: Rgb, what: &'static str) -> Spot {
    Spot {
        at,
        least,
        most,
        what,
    }
}

const DRESSED: [Spot; 11] = [
    spot(
        (2, 250),
        [235; 3],
        [255; 3],
        "the wallpaper, where no shadow reaches",
    ),
    spot((30, 250), [90; 3], [180; 3], "the shadow beside the window"),
    spot(
        (44, 250),
        [225, 0, 0],
        [255, 5, 30],
        "the first colour of the border",
    ),
    spot(
        (979, 250),
        [0, 0, 225],
        [30, 5, 255],
        "the second colour of the border",
    ),
    spot(
        (400, 44),
        [120, 0, 60],
        [195, 5, 135],
        "the border between its two colours",
    ),
    spot(
        (42, 42),
        [40; 3],
        [235; 3],
        "the wallpaper where the corner is cut",
    ),
    spot(
        (54, 54),
        [225, 0, 0],
        [255, 5, 30],
        "the border around the corner",
    ),
    spot(
        (400, 250),
        [117, 245, 117],
        [137, 255, 137],
        "the wallpaper through the window, left",
    ),
    spot(
        (496, 250),
        [84, 212, 84],
        [104, 232, 104],
        "the blurred edge of the wallpaper, left",
    ),
    spot(
        (528, 250),
        [21, 149, 21],
        [41, 169, 41],
        "the blurred edge of the wallpaper, right",
    ),
    spot(
        (640, 250),
        [0, 118, 0],
        [10, 138, 10],
        "the wallpaper through the window, right",
    ),
];

const PLAIN: [Spot; 6] = [
    spot(
        (0, 0),
        [117, 245, 117],
        [137, 255, 137],
        "the window in the corner of the screen",
    ),
    spot(
        (2, 250),
        [117, 245, 117],
        [137, 255, 137],
        "the window at the edge of the screen",
    ),
    spot(
        (44, 250),
        [117, 245, 117],
        [137, 255, 137],
        "the window where its border was",
    ),
    spot(
        (509, 250),
        [117, 245, 117],
        [137, 255, 137],
        "the sharp edge of the wallpaper, left",
    ),
    spot(
        (514, 250),
        [0, 118, 0],
        [10, 138, 10],
        "the sharp edge of the wallpaper, right",
    ),
    spot(
        (1023, 250),
        [0, 118, 0],
        [10, 138, 10],
        "the window at the other edge of the screen",
    ),
];

const SMALL: [Spot; 9] = [
    spot((8, 8), [130; 3], [150; 3], "the dimmed wallpaper"),
    spot(
        (30, 50),
        [10, 14, 20],
        [30, 34, 40],
        "the field that says what is looked for",
    ),
    spot(
        (372, 147),
        [55, 202, 172],
        [85, 232, 207],
        "the box of the workspace's number",
    ),
    spot(
        (370, 164),
        [130; 3],
        [150; 3],
        "the dimmed wallpaper where the card's corner is cut",
    ),
    spot(
        (450, 164),
        [156; 3],
        [190; 3],
        "the wallpaper of the card under the window's shadow",
    ),
    spot(
        (420, 273),
        [117, 245, 117],
        [137, 255, 137],
        "the small window, left",
    ),
    spot(
        (600, 273),
        [0, 118, 0],
        [10, 138, 10],
        "the small window, right",
    ),
    spot(
        (391, 345),
        [209, 217, 226],
        [229, 237, 246],
        "the label on the window",
    ),
    spot(
        (420, 500),
        [235; 3],
        [255; 3],
        "the card for a new workspace",
    ),
];

const EMPTY: [Spot; 1] = [spot((2, 250), [0; 3], [0; 3], "the empty screen")];

impl Shot {
    pub fn read(png: &[u8]) -> Result<Shot, String> {
        let wrong = |e: png::DecodingError| format!("the screenshot is no PNG: {e}");
        let mut reader = png::Decoder::new(Cursor::new(png))
            .read_info()
            .map_err(wrong)?;
        let bytes = reader
            .output_buffer_size()
            .ok_or("the screenshot is too big")?;
        let mut pixels = vec![0; bytes];
        let told = reader.next_frame(&mut pixels).map_err(wrong)?;
        if (told.color_type, told.bit_depth) != (png::ColorType::Rgb, png::BitDepth::Eight) {
            return Err(format!(
                "the screenshot holds {:?} in {:?} bits, not Rgb in eight",
                told.color_type, told.bit_depth
            ));
        }
        Ok(Shot {
            width: usize::try_from(told.width).map_err(|e| e.to_string())?,
            pixels,
        })
    }

    fn brightest(&self) -> u8 {
        self.pixels.iter().copied().max().unwrap_or(0)
    }

    fn at(&self, (x, y): (usize, usize)) -> Option<Rgb> {
        let row = self
            .pixels
            .chunks_exact(self.width.checked_mul(3)?)
            .nth(y)?;
        row.chunks_exact(3).nth(x)?.try_into().ok()
    }

    fn lacks(&self, spots: &[Spot]) -> Vec<String> {
        spots
            .iter()
            .filter_map(|spot| {
                let seen = self.at(spot.at);
                let fits = seen.is_some_and(|seen| {
                    let mut channels = seen.iter().zip(spot.least.iter().zip(&spot.most));
                    channels.all(|(seen, (least, most))| (least..=most).contains(&seen))
                });
                (!fits).then(|| {
                    format!(
                        "{} at {:?} is {seen:?}, not between {:?} and {:?}",
                        spot.what, spot.at, spot.least, spot.most
                    )
                })
            })
            .collect()
    }

    pub fn undressed(&self) -> Vec<String> {
        self.lacks(&DRESSED)
    }

    pub fn dressed(&self) -> Vec<String> {
        self.lacks(&PLAIN)
    }

    pub fn whole(&self) -> Vec<String> {
        self.lacks(&SMALL)
    }

    fn holds(&self, color: Rgb) -> bool {
        self.pixels.chunks_exact(3).any(|seen| {
            let mut channels = seen.iter().zip(color);
            channels.all(|(seen, wanted)| seen.abs_diff(wanted) <= 2)
        })
    }

    pub fn unnumbered(&self) -> Vec<String> {
        let own = [("numbers", INK), ("ground", GROUND)];
        own.into_iter()
            .filter(|(_, color)| !self.holds(*color))
            .map(|(what, color)| format!("nothing has {color:?}, the colour of Bach's {what}"))
            .collect()
    }

    pub fn numbered(&self) -> Vec<String> {
        let own = [("numbers", INK), ("ground", GROUND)];
        own.into_iter()
            .filter(|(_, color)| self.holds(*color))
            .map(|(what, color)| format!("something has {color:?}, the colour of Bach's {what}"))
            .chain(self.lacks(&EMPTY))
            .collect()
    }
}

struct Scene(Child);

impl Scene {
    fn start(bach: &mut Child) -> Result<Scene, String> {
        listening(bach, "before it took Wayland clients")?;
        let mut child = Command::new(this_program()?)
            .arg("wayland-scene")
            .env("XDG_RUNTIME_DIR", RUNTIME)
            .env("WAYLAND_DISPLAY", SOCKET)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start the wallpaper and its window: {e}"))?;
        let out = child.stdout.take();
        let scene = Scene(child);
        let out = out.ok_or("the wallpaper's lines cannot be read")?;
        let (shown, sees) = mpsc::sync_channel(1);
        spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                say(&format!("wayland-scene| {line}"));
                if line.starts_with(WINDOW) {
                    let _ = shown.try_send(());
                }
            }
        });
        sees.recv_timeout(SEEN_WITHIN)
            .map_err(|e| format!("the window over the wallpaper was told no size: {e}"))?;
        Ok(scene)
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn write_wm_settings(text: Option<&str>) -> Result<(), String> {
    let file = Path::new(SETTINGS_HOME).join("bach/wm.kdl");
    match text {
        Some(text) => fs::write(&file, text),
        None => fs::remove_file(&file),
    }
    .map_err(|e| format!("cannot change {}: {e}", file.display()))
}

#[derive(Clone, Copy)]
struct Patience {
    started: Instant,
    calm: Instant,
    until: Instant,
}

fn left_out(status: &str) -> Option<&str> {
    status.lines().find(|line| line.starts_with(STRAINED))
}

fn strained(status: &str) -> bool {
    left_out(status).is_some()
}

struct Quiet {
    left_out: Option<String>,
    lasts: Duration,
}

impl Quiet {
    fn from(status: &str) -> Quiet {
        Quiet {
            left_out: left_out(status).map(str::to_string),
            lasts: UNDISTURBED,
        }
    }

    fn ends(&mut self, status: &str, waited: Duration) -> bool {
        let now = left_out(status);
        if now.is_none() || now != self.left_out.as_deref() {
            *self = Quiet::from(status);
            return true;
        }
        let over = waited >= self.lasts;
        if over {
            self.lasts *= 2;
        }
        over
    }
}

impl Patience {
    fn from(now: Instant) -> Patience {
        Patience {
            started: now,
            calm: now,
            until: now + SEEN_UNDER_STRAIN_WITHIN,
        }
    }

    fn at_most(self, until: Instant) -> Patience {
        Patience {
            until: self.until.min(until),
            ..self
        }
    }

    fn ends(&mut self, status: &str, now: Instant) -> bool {
        if strained(status) {
            self.calm = now;
        }
        now.duration_since(self.calm) > SEEN_WITHIN || now > self.until
    }
}

fn shot(bach: &Path) -> Result<Shot, String> {
    shots_taken(bach, 1)?;
    let path = Path::new(SHOTS).join(SHOT);
    let png = fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Shot::read(&png)
}

pub fn brightest(bach: &Path) -> Result<u8, String> {
    shot(bach).map(|shot| shot.brightest())
}

fn seen(bach: &Path, what: &str, problems: impl Fn(&Shot) -> Vec<String>) -> Result<(), String> {
    seen_with(Patience::from(Instant::now()), bach, what, problems)
}

fn seen_with(
    mut patience: Patience,
    bach: &Path,
    what: &str,
    problems: impl Fn(&Shot) -> Vec<String>,
) -> Result<(), String> {
    let mut quiet = Quiet::from(&bachctl(bach, &["status"])?);
    loop {
        let missing = problems(&shot(bach)?);
        if missing.is_empty() {
            say(&format!(
                "vm-guest: the picture of the screen shows {what}, after {} ms",
                patience.started.elapsed().as_millis()
            ));
            return Ok(());
        }
        let looked = Instant::now();
        loop {
            sleep(POLL);
            let status = bachctl(bach, &["status"])?;
            if patience.ends(&status, Instant::now()) {
                return Err(format!(
                    "the picture of the screen does not show {what} within {} s: {}; bachctl status said: {status}",
                    patience.started.elapsed().as_secs(),
                    missing.join("; ")
                ));
            }
            if quiet.ends(&status, looked.elapsed()) {
                break;
            }
        }
    }
}

pub(super) fn asks(program: &Path, words: &[&str]) -> Result<String, String> {
    let asked = Command::new(program)
        .arg("msg")
        .args(words)
        .env("XDG_RUNTIME_DIR", RUNTIME)
        .env("WAYLAND_DISPLAY", SOCKET)
        .output()
        .map_err(|e| format!("cannot start {}: {e}", program.display()))?;
    if asked.status.success() {
        return Ok(String::from_utf8_lossy(&asked.stdout).into_owned());
    }
    Err(format!(
        "bach-wm msg {} failed ({}): {}",
        words.join(" "),
        asked.status,
        String::from_utf8_lossy(&asked.stderr)
    ))
}

fn accepted(settings: &str) -> Result<(), String> {
    let started = Instant::now();
    while !fs::read(KEPT).is_ok_and(|kept| holds(&kept, settings.as_bytes())) {
        if started.elapsed() >= SETTLE {
            return Err(format!(
                "bach did not keep a copy of the settings {settings:?} within {} seconds",
                SETTLE.as_secs()
            ));
        }
        sleep(POLL);
    }
    Ok(())
}

fn starting(bach: &Path) -> Result<(), String> {
    let shown = bachctl(bach, &["wm"])?;
    if shown.starts_with(STARTING) {
        return Ok(());
    }
    Err(format!(
        "the window manager was not starting any more after the look at the empty screen: {shown}"
    ))
}

pub fn drawn(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    write_settings(NEVER_IN_CONTROL)?;
    write_wm_settings(Some(WM_SETTINGS))?;
    let program = bach.with_file_name("bach-wm");
    let gpu = ["--draw", "gpu"];
    let run = session_told(
        bach,
        &gpu,
        &[],
        LOOKS_RUN,
        Ending::Signal("INT"),
        NO_BUS,
        |child| {
            listening(child, "before it took Wayland clients")?;
            first_lit(child, &named(&[0]))?;
            seen(
                bach,
                "an empty screen while a window manager starts",
                Shot::numbered,
            )?;
            starting(bach)?;
            accepted(NEVER_IN_CONTROL)?;
            write_settings(UNMANAGED)?;
            accepted(UNMANAGED)?;
            bachctl(bach, &["wm", "restart"])?;
            seen(
                bach,
                "Bach's own numbers without a window manager",
                Shot::unnumbered,
            )?;
            write_settings(&format!(
                "version 1\nwindow-manager {}\n",
                passing::starts(&program)
            ))?;
            in_control(bach, None)?;
            seen(
                bach,
                "nothing of Bach's own with a window manager",
                Shot::numbered,
            )?;
            let _scene = Scene::start(child)?;
            seen(
                bach,
                "a window with every look bach-wm asked for",
                Shot::undressed,
            )?;
            asks(&program, &["fullscreen"])?;
            seen(bach, "a fullscreen window without any look", Shot::dressed)?;
            asks(&program, &["fullscreen"])?;
            seen(bach, "the looks again after fullscreen", Shot::undressed)?;
            passing::killed_on_the_way(bach, &program)?;
            seen(
                bach,
                "the looks again after bach-wm was killed",
                Shot::undressed,
            )?;
            asks(&program, &["overview"])?;
            seen(bach, "the overview with its labels", Shot::whole)?;
            asks(&program, &["overview"])?;
            seen(bach, "the looks again after the overview", Shot::undressed)
        },
    );
    write_wm_settings(None)?;
    Ok(ended(run, "a stop signal"))
}

#[cfg(test)]
mod tests;
