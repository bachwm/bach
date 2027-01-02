use super::managed::{children, settings_with, this_program};
use super::mouse::Mouse;
use super::*;

const SHOWING: &str = "beside";
const RUN: u64 = 400;
const WITHIN: Duration = Duration::from_secs(25);
const PICTURES_READ: usize = 20;
const ALL_BLACK: &str = "0x4c4126bf";
const THE_POINTER_ON_BLACK: &str = "0xfbbdc6cd";
const BACHS_OWN_POINTER: &[(&str, &str)] = &[("XCURSOR_THEME", "none")];
const LEFT_THERE: &str = "the other card still shows the session on another console";
const PRESSED_AGAIN: Duration = Duration::from_secs(1);
const CTRL: &str = "29";
const ALT: &str = "56";
const CARRIED_WRONG: &str =
    "the picture carried to the other card is not the one of the drawing card";
const SHOWS: &str = "other graphics card: beside; shows on its monitors what the first one draws\n";
const CLOSED: &str = "other graphics card: beside; not used, no monitor detected on it\n";
const TAKEN_OVER: &str = "graphics card: /dev/dri/card1 (beside)\n";
const DRAWN_BESIDE: &str =
    "other graphics card: bach; shows on its monitors what the first one draws\n";

const DRAWS_ALONE: &str = "graphics card: /dev/dri/card0 (bach)\n";
const OFTEN: Duration = Duration::from_millis(2);
const PICTURES_AT_THE_LOCK: usize = 60;
const TURNED: &str = "output \"port:Virtual-2\" { turned right; scale 1.25 }\n";
const MIRRORED: &str = "output \"port:Virtual-2\" { mirror \"port:Virtual-1\" }\n";
const ALONE: &str = "graphics card: /dev/dri/card0 (bach)\ndrawing: ";
const CARD_FILES: &str = "/dev/dri/card";

pub(super) fn two_cards(bach: &Path, first_problem: bool) -> Result<Vec<String>, String> {
    let home = active_vt()?;
    let plain = settings_with(&this_program()?, &["--quiet"]);
    let mut problems = Vec::new();
    type Tries<'a> = Box<dyn FnOnce(&mut Child) -> Result<(), String> + 'a>;
    let runs: [(&[&str], String, Tries<'_>); 5] = [
        (
            &["--draw", "gpu"],
            AWAKE.to_string(),
            Box::new(|child| {
                told(bach, "drawing: the GPU")?;
                lit_by_both(bach, home, child)
            }),
        ),
        (
            &["--draw", "cpu"],
            format!("{AWAKE}{TURNED}"),
            Box::new(|child| lit_by_both(bach, home, child)),
        ),
        (
            &["--draw", "gpu"],
            format!("{plain}{MIRRORED}drawing-card {SHOWING:?}\n"),
            Box::new(|child| mirrored(bach, child, TAKEN_OVER)),
        ),
        (
            &["--draw", "cpu"],
            format!("{plain}{MIRRORED}drawing-card \"0000:99:00.0\"\n"),
            Box::new(|child| mirrored(bach, child, DRAWS_ALONE)),
        ),
        (
            &["--safe-mode"],
            AWAKE.to_string(),
            Box::new(|_| only_one_when_safe(bach)),
        ),
    ];
    for (words, settings, tries) in runs {
        write_settings(&settings)?;
        plugs(DEVICE_NAME, true)?;
        plugs(SHOWING, true)?;
        let ending = Ending::Signal("TERM");
        let run = session_told(bach, words, BACHS_OWN_POINTER, RUN, ending, NO_BUS, tries);
        problems.extend(ended(run, "a stop signal"));
        problems.extend(lit_are(false, false).err());
        if first_problem && !problems.is_empty() {
            break;
        }
    }
    Ok(problems)
}

fn lit_by_both(bach: &Path, home: u32, child: &mut Child) -> Result<(), String> {
    both_show(bach, SHOWS, "bach started with two graphics cards")?;
    shots_taken(bach, 2)?;
    nobody_else_holds_a_card(child.id())?;
    unplugged_and_back(bach)?;
    let app = App::start(child)?;
    window_drawn(bach)?;
    app.stop()?;
    locked(bach, home)?;
    left_by_the_keys(bach, home.saturating_add(1))?;
    within(|| all_black(&picture(SHOWING)?, LEFT_THERE))?;
    switch(home)?;
    both_show(bach, SHOWS, "the console came back")?;
    enabled(SHOWING, false)?;
    told(bach, ALONE)?;
    enabled(SHOWING, true)?;
    both_show(bach, SHOWS, "the card that only shows went and came back")?;
    enabled(DEVICE_NAME, false)?;
    told(bach, TAKEN_OVER)?;
    enabled(DEVICE_NAME, true)?;
    both_show(bach, DRAWN_BESIDE, "the card that drew went and came back")
}

fn mirrored(bach: &Path, child: &mut Child, draws: &str) -> Result<(), String> {
    let same = |when: &str| match (picture(DEVICE_NAME)?, picture(SHOWING)?) {
        (one, other) if one == other && one != ALL_BLACK => Ok(()),
        (one, other) => Err(format!("{when}: {CARRIED_WRONG} ({one}, {other})")),
    };
    lit_are(true, true)?;
    told(bach, draws)?;
    let app = App::start(child)?;
    window_drawn_on_both(bach)?;
    app.stop()?;
    within(|| same("a monitor mirrors one of the other card"))?;
    let before = picture(SHOWING)?;
    Mouse::wanders()?;
    same("the mouse moved")?;
    if picture(SHOWING)? == before {
        return Err("the mouse moved and no picture changed".to_string());
    }
    screens_off(bach)?;
    screens_on(bach)?;
    lit_are(true, true)?;
    within(|| same("the screens were switched off and on"))
}

fn only_one_when_safe(bach: &Path) -> Result<(), String> {
    told(bach, DRAWS_ALONE)?;
    lit_are(true, false).map_err(|why| format!("in safe mode {why}"))?;
    sleep(STAYS_OFF_FOR);
    lit_are(true, false).map_err(|why| format!("in safe mode {why}"))
}

fn screens_off(bach: &Path) -> Result<(), String> {
    bachctl(bach, &["screens", "off"])?;
    lit_are(false, false)
}

fn screens_on(bach: &Path) -> Result<(), String> {
    bachctl(bach, &["screens", "on"]).map(drop)
}

fn nobody_else_holds_a_card(core: u32) -> Result<(), String> {
    let mut parts = children(core)?;
    let mut looked = 0;
    while let Some(part) = parts.get(looked).copied() {
        looked += 1;
        parts.extend(children(part).unwrap_or_default());
        let Ok(handles) = fs::read_dir(format!("/proc/{part}/fd")) else {
            continue;
        };
        for handle in handles.flatten() {
            let to = fs::read_link(handle.path()).unwrap_or_default();
            if to.to_string_lossy().starts_with(CARD_FILES) {
                return Err(format!("{part}, started by bach, holds {}", to.display()));
            }
        }
    }
    if looked == 0 {
        return Err("bach has no starter whose files could be looked at".to_string());
    }
    Ok(())
}

fn left_by_the_keys(bach: &Path, to: u32) -> Result<(), String> {
    let function_key = (58 + to).to_string();
    let keys = [CTRL, ALT, function_key.as_str()];
    Keyboard::heard_by_pressing(&keys, PRESSED_AGAIN, || {
        active_vt().is_ok_and(|vt| vt == to)
    })?;
    told(bach, "session: switched away\n")
}

fn unplugged_and_back(bach: &Path) -> Result<(), String> {
    plugs(SHOWING, false)?;
    told(bach, CLOSED)?;
    lit_are(true, false).map_err(|why| format!("with one monitor unplugged {why}"))?;
    plugs(SHOWING, true)?;
    both_show(
        bach,
        SHOWS,
        "the monitor of the other card was plugged in again",
    )
}

fn locked(bach: &Path, home: u32) -> Result<(), String> {
    let mut lock = Lock::start()?;
    lock.heard(locker::LOCKED, "with two graphics cards")?;
    let holds = |when: &str, step: &dyn Fn() -> Result<(), String>| {
        if let Err(why) = only_the_lock(when, step) {
            return Err(format!("{why}\n{}", status(bach)?));
        }
        shows_lock(bach, LOCK_HELD, locker::PICTURES, when)
    };
    holds("the session was locked on two graphics cards", &|| Ok(()))?;
    no_shot_while_locked(bach)?;
    plugs(SHOWING, false)?;
    lit_are(true, false)?;
    holds(
        "a monitor of the other card was plugged in at the lock",
        &|| plugs(SHOWING, true),
    )?;
    screens_off(bach)?;
    holds("the screens were switched off and on at the lock", &|| {
        screens_on(bach)
    })?;
    left_by_the_keys(bach, home.saturating_add(1))?;
    holds("the console came back at the lock", &|| switch(home))?;
    for (gone, still) in [
        (SHOWING, ALONE),
        (DEVICE_NAME, TAKEN_OVER),
        (SHOWING, ALONE),
    ] {
        enabled(gone, false)?;
        told(bach, still)?;
        let when = format!("the card {gone} went and came back at the lock");
        holds(&when, &|| enabled(gone, true))?;
    }
    lock.kill()?;
    let when = "the lock program was killed on two graphics cards";
    shows_lock(bach, LOCK_GONE, 0, when)?;
    let mut again = Lock::start()?;
    again.heard(locker::LOCKED, "when it took over the lock")?;
    again.unlock()?;
    both_show(bach, SHOWS, "the session was unlocked")
}

struct Seen {
    card: &'static str,
    pictures: std::io::Lines<BufReader<fs::File>>,
}

impl Seen {
    fn from(card: &'static str, crtc: u32) -> Result<Seen, String> {
        let crc = Path::new(DEBUGFS).join(format!("dri/{card}/crtc-{crtc}/crc"));
        write(&crc.join("control"), "auto")?;
        let data = fs::File::open(crc.join("data"))
            .map_err(|e| format!("cannot read what {card} shows: {e}"))?;
        let pictures = BufReader::new(data).lines();
        Ok(Seen { card, pictures })
    }

    fn next(&mut self) -> Result<String, String> {
        let line = self.pictures.next().transpose();
        let line = line.map_err(|e| format!("cannot read what {} shows: {e}", self.card))?;
        let line = line.ok_or_else(|| format!("{} shows nothing more", self.card))?;
        Ok(line
            .split_whitespace()
            .last()
            .unwrap_or_default()
            .to_string())
    }
}

fn shows_lock(bach: &Path, held: &str, pictures: usize, when: &str) -> Result<(), String> {
    within(|| lock_shown(bach, held, 2, pictures, &[], when).map(drop))
}

fn all_black(shown: &str, when: &str) -> Result<(), String> {
    if shown == ALL_BLACK {
        Ok(())
    } else {
        Err(format!("{when}: a monitor shows {shown} instead of black"))
    }
}

fn only_the_lock(when: &str, step: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let stepped = &AtomicBool::new(false);
    std::thread::scope(|watches| {
        let watched = [DEVICE_NAME, SHOWING]
            .map(|card| watches.spawn(move || turns_black(card, when, stepped)));
        let step = step();
        stepped.store(true, Ordering::Relaxed);
        watched.into_iter().try_for_each(|watched| {
            let seen = watched.join();
            seen.unwrap_or_else(|_| Err(format!("{when}: nobody watched a monitor")))
        })?;
        step
    })
}

fn turns_black(card: &'static str, when: &str, stepped: &AtomicBool) -> Result<(), String> {
    let until = Instant::now() + WITHIN;
    while let Err(why) = is_lit(card, true) {
        if Instant::now() >= until {
            return Err(format!("{when}: {why}"));
        }
        sleep(OFTEN);
    }
    let mut seen = Seen::from(card, 0)?;
    let mut black = 0;
    while black < PICTURES_AT_THE_LOCK {
        let shown = seen.next()?;
        match shown.as_str() {
            ALL_BLACK => black += usize::from(stepped.load(Ordering::Relaxed)),
            THE_POINTER_ON_BLACK if Instant::now() < until => black = 0,
            _ => return Err(format!("{when}: {card} showed {shown}")),
        }
    }
    Ok(())
}

fn both_show(bach: &Path, says: &str, when: &str) -> Result<(), String> {
    let shown = lit_are(true, true)
        .and_then(|()| told(bach, says))
        .and_then(|()| {
            within(|| {
                for card in [DEVICE_NAME, SHOWING] {
                    if Seen::from(card, 0)?.next()? == ALL_BLACK {
                        return Err(format!("the monitor of {card} is black"));
                    }
                }
                Ok(())
            })
        });
    shown.map_err(|why| format!("{when}: {why}"))?;
    say(&format!("vm-guest: {when}: both cards show their screen"));
    Ok(())
}

fn told(bach: &Path, wanted: &str) -> Result<(), String> {
    within(|| {
        let status = status(bach)?;
        if status.contains(wanted) {
            Ok(())
        } else {
            Err(format!("bachctl status does not say {wanted:?}:\n{status}"))
        }
    })
}

fn lit_are(one: bool, other: bool) -> Result<(), String> {
    within(|| is_lit(DEVICE_NAME, one).and_then(|()| is_lit(SHOWING, other)))
}

fn is_lit(card: &str, wanted: bool) -> Result<(), String> {
    let path = Path::new(DEBUGFS).join("dri").join(card).join("state");
    let state =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    match lit(&parse_state(&state))?.len() {
        shown if shown == usize::from(wanted) => Ok(()),
        shown => Err(format!("the card {card} had {shown} lit screens")),
    }
}

pub(super) fn comes_to_the_login() -> Result<(), String> {
    let when = "a second graphics card came while the login screen stood there";
    a_card(&device(SHOWING), 1, &[true])?;
    within(|| {
        is_lit(SHOWING, true)?;
        let shown = picture(SHOWING)?;
        let login = [rests_at(DEVICE_NAME, 0)?, rests_at(DEVICE_NAME, 1)?];
        (shown != ALL_BLACK && login.contains(&shown))
            .then_some(())
            .ok_or_else(|| format!("its monitor shows {shown} and the others {login:?}"))
    })
    .map_err(|why| format!("{when}: {why}"))
}

pub(super) fn goes_with_the_login() -> Result<(), String> {
    within(|| is_lit(SHOWING, false))
        .map_err(|why| format!("the login let somebody in and left its picture: {why}"))?;
    say("vm-guest: the login screen stood on two graphics cards and left both");
    enabled(SHOWING, false)
}

fn within(reached: impl Fn() -> Result<(), String>) -> Result<(), String> {
    let until = Instant::now() + WITHIN;
    loop {
        match reached() {
            Err(why) if Instant::now() >= until => return Err(why),
            Err(_) => sleep(POLL),
            Ok(()) => return Ok(()),
        }
    }
}

fn picture(card: &'static str) -> Result<String, String> {
    rests_at(card, 0)
}

fn rests_at(card: &'static str, crtc: u32) -> Result<String, String> {
    let mut seen = Seen::from(card, crtc)?;
    let mut last = String::new();
    for _ in 0..PICTURES_READ {
        let now = seen.next()?;
        if now == last {
            return Ok(last);
        }
        last = now;
    }
    Err(format!("what {card} shows did not come to rest"))
}

fn plugs(card: &str, plugged: bool) -> Result<(), String> {
    let status = device(card).join("connectors/connector0/status");
    write(&status, if plugged { "1" } else { "2" })
}

fn enabled(card: &str, there: bool) -> Result<(), String> {
    write(&device(card).join("enabled"), if there { "1" } else { "0" })
}

fn device(card: &str) -> PathBuf {
    Path::new(DEVICE).with_file_name(card)
}

pub(super) fn cards_with_one_screen() -> Result<(), String> {
    a_card(Path::new(DEVICE), 1, &[true])?;
    a_card(&device(SHOWING), 1, &[true])
}
