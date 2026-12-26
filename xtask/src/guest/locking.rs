use super::*;

pub(super) const EXAMPLE: &str = include_str!("../../../examples/bach-monitors.py");
pub(super) const EXAMPLE_LINES: usize = 500;
pub(super) const ASKED_OFF: Step = Step {
    what: "bachctl asked for the screens off",
    changes: &[],
    moves: &[],
    lit: Some(&[]),
};
pub(super) const ASKED_ON: Step = Step {
    what: "bachctl asked for the screens on again",
    changes: &[],
    moves: &[],
    lit: Some(&[1]),
};
pub(super) const BACK_WHILE_ON: Step = Step {
    what: "the screen that was unplugged while the screens were off is plugged in again",
    changes: &[(2, true)],
    moves: &[],
    lit: Some(&[1, 2]),
};
pub const SWITCHED_OFF: &str =
    "the screens are asked off; `bachctl screens on` or a key press lights them again\n";
pub const OFF_ALREADY: &str = "the screens were asked off already\n";
pub const SWITCHED_ON: &str = "the screens are asked on again\n";
pub(super) const OFF_IN_STATUS: [&str; 3] = [
    "screens: switched off on request",
    "screens lit: 0\n",
    ": dark; switched off on request\n",
];
pub(super) const STAYS_OFF_FOR: Duration = Duration::from_secs(1);
pub(super) const LOCK_GONE: &str =
    "lock: locked; its lock program went away, the next one takes over\n";
pub(super) const LOCKED_UNPLUG: Step = Step {
    what: "a lit screen is unplugged while the session is locked",
    changes: &[(1, false)],
    moves: &[],
    lit: Some(&[2]),
};
pub(super) const LOCKED_PLUG: Step = Step {
    what: "another screen is plugged in while the session is locked",
    changes: &[(0, true)],
    moves: &[],
    lit: Some(&[0, 2]),
};
pub(super) const LOCKED_QUIT_KEYS: Step = Step {
    what: "Ctrl+Alt+Backspace was pressed while the session is locked",
    changes: &[],
    moves: &[],
    lit: Some(&[1, 2]),
};
pub(super) const LOCKED_BACK: Step = Step {
    what: "the first screens are plugged in again while the session is locked",
    changes: &[(0, false), (1, true)],
    moves: &[],
    lit: Some(&[1, 2]),
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drew {
    pub connector: u32,
    pub frames: u64,
    pub locked: u64,
    pub bared: u64,
    pub shows_lock: bool,
    pub pictures: usize,
    pub padlock: bool,
    pub helps: bool,
}

pub fn drew(status: &str) -> Vec<Drew> {
    status
        .lines()
        .filter(|line| line.trim_start().starts_with("connector ") && line.contains(" on CRTC "))
        .filter_map(|line| {
            let connector = line
                .trim_start()
                .strip_prefix("connector ")?
                .split(' ')
                .next()?
                .parse()
                .ok()?;
            let (_, counts) = line.split_once(", place ")?;
            let mut parts = counts.split(", ");
            let _place = parts.next()?;
            let frames = parts.next()?.strip_suffix(" frames")?.parse().ok()?;
            let mut locked = 0;
            let mut last = parts.next()?;
            if let Some(count) = last.strip_suffix(" of them locked") {
                locked = count.parse().ok()?;
                last = parts.next()?;
            }
            let mut bared = 0;
            if let Some(count) = last.strip_suffix(" locked with app pictures") {
                bared = count.parse().ok()?;
                last = parts.next()?;
            }
            let (pictures, kind) = last.split_once(' ')?;
            let mark = parts.next();
            Some(Drew {
                connector,
                frames,
                locked,
                bared,
                shows_lock: kind == "lock pictures",
                pictures: pictures.parse().ok()?,
                padlock: mark.is_some_and(|mark| mark.starts_with("padlock shown")),
                helps: mark == Some("padlock shown with help"),
            })
        })
        .collect()
}

pub fn lock_unshown(
    status: &str,
    held: &str,
    screens: usize,
    pictures: usize,
    since: &[Drew],
) -> Option<String> {
    let drawn = drew(status);
    if !status.contains(held) {
        return Some(format!("bachctl status does not say {:?}", held.trim_end()));
    }
    if drawn.len() != screens {
        return Some(format!(
            "bachctl status names {} lit screens, not {screens}",
            drawn.len()
        ));
    }
    if drawn
        .iter()
        .any(|screen| screen.frames == 0 || !screen.shows_lock)
    {
        return Some("a lit screen's last frame was not drawn locked".to_string());
    }
    if let Some(bared) = drawn.iter().find(|screen| screen.bared > 0) {
        return Some(format!(
            "the screen of connector {} drew {} frames locked with app pictures",
            bared.connector, bared.bared
        ));
    }
    if drawn.iter().any(|screen| screen.pictures != pictures) {
        return Some(format!(
            "a locked screen's last frame did not hold exactly the {pictures} pictures of the lock program"
        ));
    }
    if let Some(screen) = drawn.iter().find(|s| s.padlock != (pictures == 0)) {
        return Some(format!(
            "the screen of connector {} shows {} padlock over {pictures} pictures of a lock program",
            screen.connector,
            if screen.padlock { "a" } else { "no" }
        ));
    }
    if let Some(screen) = drawn.iter().find(|screen| screen.helps != screen.padlock) {
        return Some(format!(
            "the screen of connector {} does not say under its padlock what brings a lock program back",
            screen.connector
        ));
    }
    let opened = if since.is_empty() {
        Vec::new()
    } else {
        desktop_shown(since, &drawn)
    };
    if !opened.is_empty() {
        return Some(format!(
            "the screens of connectors {opened:?} drew a frame that was not locked"
        ));
    }
    let stale = drawn.iter().find(|screen| {
        since.iter().any(|old| {
            let changed = (old.pictures, old.padlock) != (screen.pictures, screen.padlock);
            old.connector == screen.connector && changed && old.frames >= screen.frames
        })
    });
    if let Some(stale) = stale {
        return Some(format!(
            "the screen of connector {} shows something else and drew no frame for it",
            stale.connector
        ));
    }
    None
}

pub fn unlocked_since_lit(drawn: &[Drew]) -> Option<String> {
    if drawn.is_empty() {
        return Some("bachctl status names no lit screen".to_string());
    }
    drawn
        .iter()
        .find(|screen| screen.locked != screen.frames)
        .map(|screen| {
            format!(
                "the screen of connector {} drew {} frames since it was lit, only {} of them locked",
                screen.connector, screen.frames, screen.locked
            )
        })
}

pub fn desktop_shown(before: &[Drew], after: &[Drew]) -> Vec<u32> {
    let open = |screen: &Drew| screen.frames.saturating_sub(screen.locked);
    after
        .iter()
        .filter(|screen| {
            let earlier = before
                .iter()
                .find(|old| old.connector == screen.connector)
                .map_or(0, open);
            open(screen) > earlier
        })
        .map(|screen| screen.connector)
        .collect()
}

pub(super) const LOCK_LINES: [&str; 3] = [locker::LOCKED, locker::FINISHED, locker::UNLOCKED];
pub(super) const MOST_KEYS: usize = 9;
#[derive(Default)]
pub(super) struct Said {
    pub(super) lines: Vec<&'static str>,
    pub(super) keys: Vec<String>,
    pub(super) tried: bool,
}

impl Said {
    pub(super) fn take(&mut self, line: &str) {
        if let Some(key) = line.strip_prefix(locker::KEY) {
            match key.strip_prefix(TRIED) {
                Some(moved) => self.tried |= moved == locker::UP,
                None if self.keys.len() < MOST_KEYS => self.keys.push(key.to_string()),
                None => {}
            }
        } else if let Some(known) = LOCK_LINES.iter().find(|known| **known == line)
            && !self.lines.contains(known)
        {
            self.lines.push(known);
        }
    }
}

pub(super) fn chord(keys: &[&str]) -> Vec<String> {
    keys.iter()
        .map(|key| format!("{key}{}", locker::DOWN))
        .chain(keys.iter().rev().map(|key| format!("{key}{}", locker::UP)))
        .collect()
}

pub(super) fn whole(keys: &[&str], heard: &[String], when: &str) -> Result<(), String> {
    let wanted = chord(keys);
    if heard == wanted {
        Ok(())
    } else {
        Err(format!(
            "the lock program heard the keys {heard:?} and not {wanted:?} when {when}"
        ))
    }
}

pub(super) struct Lock {
    pub(super) child: Child,
    pub(super) asks: Option<std::process::ChildStdin>,
    pub(super) said: Arc<Mutex<Said>>,
}

impl Lock {
    pub(super) fn start() -> Result<Lock, String> {
        let this = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
        let mut child = Command::new(this)
            .args(["wayland-lock", locker::TELLS_KEYS])
            .env("XDG_RUNTIME_DIR", RUNTIME)
            .env("WAYLAND_DISPLAY", SOCKET)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start the lock program: {e}"))?;
        let said = Arc::new(Mutex::new(Said::default()));
        let heard = Arc::clone(&said);
        if let Some(out) = child.stdout.take() {
            spawn(move || {
                for line in BufReader::new(out).lines() {
                    let Ok(line) = line else { break };
                    say(&format!("wayland-lock| {line}"));
                    if let Ok(mut said) = heard.lock() {
                        said.take(&line);
                    }
                }
            });
        }
        let asks = child.stdin.take();
        Ok(Lock { child, asks, said })
    }

    pub(super) fn hears_keys(&self) -> bool {
        self.said.lock().is_ok_and(|said| said.tried)
    }

    pub(super) fn keys_until_the_end_of(&mut self, keys: &[&str]) -> Vec<String> {
        let last = chord(keys).pop();
        let until = Instant::now() + SETTLE;
        loop {
            let ended = !matches!(self.child.try_wait(), Ok(None));
            let heard = self
                .said
                .lock()
                .map(|said| said.keys.clone())
                .unwrap_or_default();
            if ended || heard.last() == last.as_ref() || Instant::now() >= until {
                return heard;
            }
            sleep(POLL);
        }
    }

    pub(super) fn heard(&mut self, wanted: &str, when: &str) -> Result<(), String> {
        let until = Instant::now() + SETTLE;
        loop {
            if self
                .said
                .lock()
                .is_ok_and(|said| said.lines.contains(&wanted))
            {
                return Ok(());
            }
            if Instant::now() >= until {
                let stopped = self.child.try_wait().ok().flatten();
                return Err(format!(
                    "the lock program did not say {wanted:?} within {} seconds {when} (stopped: {stopped:?})",
                    SETTLE.as_secs()
                ));
            }
            sleep(POLL);
        }
    }

    pub(super) fn unlock(mut self) -> Result<(), String> {
        let asks = self
            .asks
            .as_mut()
            .ok_or("the lock program cannot be asked anything")?;
        writeln!(asks, "{}", locker::UNLOCK)
            .and_then(|()| asks.flush())
            .map_err(|e| format!("cannot ask the lock program to unlock: {e}"))?;
        self.heard(locker::UNLOCKED, "after it was asked to unlock")?;
        let _ = self.child.wait();
        Ok(())
    }

    pub(super) fn kill(mut self) -> Result<(), String> {
        self.child
            .kill()
            .map_err(|e| format!("cannot kill the lock program: {e}"))?;
        let _ = self.child.wait();
        Ok(())
    }
}

pub(super) fn lock_shown(
    bach: &Path,
    held: &str,
    screens: usize,
    pictures: usize,
    since: &[Drew],
    when: &str,
) -> Result<Vec<Drew>, String> {
    let until = Instant::now() + SETTLE;
    loop {
        let told = status(bach)?;
        match lock_unshown(&told, held, screens, pictures, since) {
            None => {
                say(&format!(
                    "vm-guest: {when}: every lit screen shows only the lock"
                ));
                return Ok(drew(&told));
            }
            Some(problem) if Instant::now() >= until => {
                return Err(format!("{when}: {problem}; bachctl status said {told:?}"));
            }
            Some(_) => sleep(POLL),
        }
    }
}

pub(super) struct Example {
    pub(super) child: Child,
    pub(super) lines: Receiver<String>,
}

impl Example {
    pub(super) fn command(words: &[&str]) -> Command {
        let mut command = Command::new("python3");
        command
            .args(["-c", EXAMPLE])
            .args(words)
            .env("BACH_SOCKET", format!("{RUNTIME}/bach-{SOCKET}.sock"))
            .stdin(Stdio::null());
        command
    }

    pub(super) fn told(words: &[&str]) -> Result<String, String> {
        let mut child = Self::command(words)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start the example program: {e}"))?;
        let stdout = child.stdout.take().map(drain);
        let stderr = child.stderr.take().map(drain);
        let ended = finish(&mut child, Instant::now() + ANSWERED_WITHIN);
        let text = collect(stdout);
        let complaint = collect(stderr);
        match ended {
            Ok(ended) if ended.success() => Ok(text),
            Ok(ended) => Err(format!(
                "the example program failed at {words:?} ({ended}): {text}{complaint}"
            )),
            Err(_) => Err(format!(
                "the example program did not end at {words:?} within {} seconds: {text}{complaint}",
                ANSWERED_WITHIN.as_secs()
            )),
        }
    }

    pub(super) fn watches() -> Result<Example, String> {
        let mut child = Self::command(&["watch"])
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start the example program: {e}"))?;
        let lines = lines_of(child.stdout.take(), EXAMPLE_LINES);
        let example = Example { child, lines };
        example.says("locked: no")?;
        Ok(example)
    }

    pub(super) fn says(&self, wanted: &str) -> Result<(), String> {
        self.hears(wanted, |line| line.contains(wanted))
    }

    pub(super) fn says_unplugged(&self, one_of: &[String]) -> Result<(), String> {
        self.hears(&format!("that one of {one_of:?} is unplugged"), |line| {
            line.contains(": unplugged")
                && line
                    .split(' ')
                    .nth(1)
                    .is_some_and(|id| one_of.iter().any(|known| known == id))
        })
    }

    pub(super) fn hears(&self, wanted: &str, found: impl Fn(&str) -> bool) -> Result<(), String> {
        let until = Instant::now() + SETTLE;
        let mut heard = Vec::new();
        while heard.len() < EXAMPLE_LINES {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let Ok(line) = self.lines.recv_timeout(left) else {
                break;
            };
            let found = found(&line);
            heard.push(line);
            if found {
                return Ok(());
            }
        }
        Err(format!(
            "the example program that watches did not say {wanted:?} in time: {heard:?}"
        ))
    }
}

impl Drop for Example {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(super) fn example_flips_and_keeps(locked: bool) -> Result<(), String> {
    let listed = Example::told(&["list"])?;
    let wanted = format!("locked: {}", if locked { "yes" } else { "no" });
    let monitor = listed
        .lines()
        .find(|line| line.contains(", flipped no, "))
        .and_then(|line| line.strip_prefix("monitor "))
        .and_then(|rest| rest.split(' ').next());
    let Some(monitor) = monitor.filter(|_| listed.contains(&wanted)) else {
        return Err(format!(
            "the example program did not list a lit monitor and say {wanted:?}: {listed:?}"
        ));
    };
    for value in ["yes", "no"] {
        let told = Example::told(&["set", monitor, "flipped", value, "--keep"])?;
        let until = Instant::now() + SETTLE;
        loop {
            let listed = Example::told(&["list"])?;
            if told == "kept\n"
                && listed.contains(&wanted)
                && flip_shown_and_kept(&listed, monitor, value)
            {
                break;
            }
            if Instant::now() >= until {
                return Err(format!(
                    "the example program did not flip and keep `flipped {value}`: {told:?}, then {listed:?}"
                ));
            }
            sleep(POLL);
        }
    }
    say(&format!(
        "vm-guest: the example program changed a monitor and kept it, {wanted}"
    ));
    Ok(())
}

pub(super) fn locked_through(bach: &Path, home: u32, child: &mut Child) -> Result<(), String> {
    example_flips_and_keeps(false)?;
    let example = Example::watches()?;
    let recording = recorded::Recording::start()?;
    recording.shows_the_screen()?;
    let window = recorded::Recording::of_a_window()?;
    window.shows_the_window()?;
    let mut lock = Lock::start()?;
    lock.heard(locker::LOCKED, "after it asked for the lock")?;
    example.says("locked: yes")?;
    let mut before = lock_shown(
        bach,
        LOCK_HELD,
        2,
        locker::PICTURES,
        &[],
        "the session was locked",
    )?;
    no_shot_while_locked(bach)?;
    example_flips_and_keeps(true)?;
    let black = recording.is_black()?;
    let black_window = window.window_is_black()?;
    let there = listed_and_plugged(&Example::told(&["list"])?);
    for step in [&LOCKED_UNPLUG, &LOCKED_PLUG, &LOCKED_BACK] {
        take(step, home, child)?;
        if step.what == LOCKED_UNPLUG.what {
            example.says_unplugged(&there)?;
        }
        let lit = step.lit.map_or(0, <[usize]>::len);
        before = lock_shown(bach, LOCK_HELD, lit, locker::PICTURES, &before, step.what)?;
        recording.is_over()?;
    }
    recording.stayed_black(&black)?;
    drop(recording);
    drop(example);
    forget(KEPT_CHANGES)?;
    lock.kill()?;
    let gone = lock_shown(
        bach,
        LOCK_GONE,
        2,
        0,
        &before,
        "the lock program was killed",
    )?;
    told_locked(bach)?;
    let mut again = Lock::start()?;
    again.heard(locker::LOCKED, "when it took over the lock")?;
    let taken = lock_shown(
        bach,
        LOCK_HELD,
        2,
        locker::PICTURES,
        &gone,
        "another lock program took over",
    )?;
    quit_keys_do_nothing(bach, child, &mut again, &taken)?;
    window.stayed_black(&black_window)?;
    again.unlock()?;
    window.shows_the_window()?;
    drop(window);
    let told = status(bach)?;
    if !locked::lock_line(&told).is_some_and(|line| line.starts_with("lock: open; ")) {
        return Err(format!(
            "bachctl status does not say that the session is open after the unlock: {told:?}"
        ));
    }
    let recording = recorded::Recording::start()?;
    recording.shows_the_screen()?;
    recording.ends_with_its_line_in_the_status(bach)?;
    say(
        "vm-guest: the session was locked through unplugs and plugs, stayed locked when its lock program was killed, and was unlocked by the next one",
    );
    Ok(())
}

pub(super) fn quit_keys_do_nothing(
    bach: &Path,
    child: &mut Child,
    lock: &mut Lock,
    before: &[Drew],
) -> Result<(), String> {
    let mut keyboard = Keyboard::heard_by(|| lock.hears_keys())?;
    keyboard.press(&QUIT_KEYS)?;
    let heard = lock.keys_until_the_end_of(&QUIT_KEYS);
    reach(&LOCKED_QUIT_KEYS, child)?;
    whole(&QUIT_KEYS, &heard, LOCKED_QUIT_KEYS.what)?;
    lock_shown(
        bach,
        LOCK_HELD,
        2,
        locker::PICTURES,
        before,
        LOCKED_QUIT_KEYS.what,
    )?;
    Ok(())
}

pub fn answered_with(asked: &str, told: &str, wanted: &str) -> Result<(), String> {
    if told == wanted {
        Ok(())
    } else {
        Err(format!("bachctl {asked} said {told:?}, not {wanted:?}"))
    }
}

pub(super) fn screens_off_and_on(
    bach: &Path,
    home: u32,
    child: &mut Child,
    app: &mut App,
) -> Result<(), String> {
    let before = blobs()?;
    let window = recorded::Recording::of_a_window()?;
    window.shows_the_window()?;
    answered_with(
        "screens off",
        &bachctl(bach, &["screens", "off"])?,
        SWITCHED_OFF,
    )?;
    reach(&ASKED_OFF, child)
        .map_err(|problem| format!("bach did not switch its screens off: {problem}"))?;
    let status = status(bach)?;
    let missing = unsaid(&status, &OFF_IN_STATUS);
    if !missing.is_empty() {
        return Err(format!(
            "with the screens asked off, the status does not say {missing:?}:\n{status}"
        ));
    }
    app.rests_while_unseen()?;
    window.rests()?;
    let heard = changes_heard()?;
    plug(&[(2, false)])?;
    let started = Instant::now();
    while changes_heard()? <= heard {
        if started.elapsed() >= SETTLE {
            return Err(
                "bach never heard that a screen was unplugged while its screens were off"
                    .to_string(),
            );
        }
        sleep(POLL);
    }
    switch(home.saturating_add(1))?;
    owned(false)?;
    switch(home)?;
    owned(true)?;
    sleep(STAYS_OFF_FOR);
    shows(&parse_state(&read_state()?), &[]).map_err(|problem| {
        format!(
            "bach lit a screen although its screens were asked off, after a screen was unplugged and the session went away and came back: {problem}"
        )
    })?;
    answered_with(
        "screens off",
        &bachctl(bach, &["screens", "off"])?,
        OFF_ALREADY,
    )?;
    answered_with(
        "screens on",
        &bachctl(bach, &["screens", "on"])?,
        SWITCHED_ON,
    )?;
    reach(&ASKED_ON, child)
        .map_err(|problem| format!("bach did not light its screens again: {problem}"))?;
    window.shows_the_window()?;
    drop(window);
    take(&BACK_WHILE_ON, home, child)?;
    no_more_blobs(before, "the screens were switched off and on again")?;
    say(
        "vm-guest: bachctl switched the screens off, they stayed dark through an unplug and a VT switch, and came back",
    );
    Ok(())
}

pub const NOTHING_TO_RETRY: &str = "no monitor is put aside; there is nothing to try again\n";
pub(super) fn nothing_to_retry(bach: &Path) -> Result<(), String> {
    let told = bachctl(bach, &["output", "retry"])?;
    if told == NOTHING_TO_RETRY {
        say("vm-guest: bachctl output retry found nothing to try again");
        Ok(())
    } else {
        Err(format!(
            "bachctl output retry said {told:?} while every screen was lit, not {NOTHING_TO_RETRY:?}"
        ))
    }
}

pub(super) fn told_locked(bach: &Path) -> Result<(), String> {
    let told = state_told(bach)?;
    if says(&told, "/session/locked", true) {
        Ok(())
    } else {
        Err(format!(
            "bachctl state does not say that the session is locked: {told}"
        ))
    }
}

pub(super) fn no_shot_while_locked(bach: &Path) -> Result<(), String> {
    told_locked(bach)?;
    match bachctl(bach, &["screenshot", SHOTS]) {
        Ok(told) => Err(format!(
            "bachctl screenshot was answered while the session is locked: {told:?}"
        )),
        Err(why) if why.contains("the session is locked") => {
            say("vm-guest: bachctl screenshot was refused while the session is locked");
            Ok(())
        }
        Err(why) => Err(format!(
            "bachctl screenshot failed while the session is locked, but not for the lock: {why}"
        )),
    }
}
