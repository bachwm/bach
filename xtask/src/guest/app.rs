use super::*;

pub(super) const KILLED: i32 = 9;
pub(super) const PACED_WITHIN: Duration = Duration::from_secs(10);
pub(super) const LOADS_WATCHED_FOR: Duration = Duration::from_secs(1);
pub(super) const REST: Duration = Duration::from_millis(100);
pub(super) const REST_SPARE: u64 = 5;
pub(super) const PICTURE_MAKER: &str = "card-picture";
pub(super) fn window_drawn(bach: &Path) -> Result<(), String> {
    drawn_on(
        bach,
        |drawn| drawn.iter().any(|pictures| *pictures > 0),
        "a lit screen draws the Wayland client's window",
        "no lit screen drew the Wayland client's window",
    )
}

pub(super) fn window_drawn_on_both(bach: &Path) -> Result<(), String> {
    drawn_on(
        bach,
        |drawn| drawn.len() == 2 && drawn.iter().all(|pictures| *pictures > 0),
        "the screen and its mirror both draw the Wayland client's window",
        "the screen and its mirror did not both draw the Wayland client's window",
    )
}

pub(super) fn drawn_on(
    bach: &Path,
    enough: impl Fn(&[u64]) -> bool,
    seen: &str,
    unseen: &str,
) -> Result<(), String> {
    let until = Instant::now() + SETTLE;
    loop {
        let told = status(bach)?;
        if enough(&pictures_drawn(&told)) {
            say(&format!("vm-guest: {seen}"));
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(format!(
                "{unseen} within {} seconds; bachctl status said {told:?}",
                SETTLE.as_secs()
            ));
        }
        sleep(POLL);
    }
}

pub(super) fn loads_each_picture_once(bach: &Path) -> Result<(), String> {
    let without = status(bach)?;
    let bar = managed::Bar::start()?;
    let started = Instant::now();
    let before = loop {
        let told = status(bach)?;
        if pictures_loaded(&told)? > pictures_loaded(&without)?
            && pictures_drawn(&told).iter().any(|pictures| *pictures > 0)
        {
            break told;
        }
        if started.elapsed() >= SETTLE {
            return Err(format!(
                "a lit screen drew no bar, or bach did not count its picture as loaded, within {} seconds; bachctl status said {told:?}",
                SETTLE.as_secs()
            ));
        }
        sleep(POLL);
    };
    sleep(LOADS_WATCHED_FOR);
    let after = status(bach)?;
    bar.stop()?;
    loaded_once([&without, &before, &after])?;
    say("vm-guest: a bar that never changed was loaded once and then no more");
    Ok(())
}

pub fn loaded_once([without, before, after]: [&str; 3]) -> Result<(), String> {
    let (earlier, later) = (drew(before), drew(after));
    let drew_on = |one: &Drew| {
        let same = earlier.iter().find(|was| was.connector == one.connector);
        same.is_some_and(|was| one.frames > was.frames)
    };
    if later.len() != 2 || !later.iter().all(drew_on) {
        return Err(format!(
            "both screens had to draw while the bar was watched: {earlier:?}, then {later:?}"
        ));
    }
    let once = pictures_loaded(without)?.saturating_add(1);
    let counted = [pictures_loaded(before)?, pictures_loaded(after)?];
    if counted != [once; 2] {
        return Err(format!(
            "bach loaded the picture of a bar that never changed not once: {once} pictures were expected, and {counted:?} counted when the bar was there and a second later"
        ));
    }
    Ok(())
}

pub(super) type Heard = ((u32, u32), Instant);

pub(super) struct App {
    pub(super) child: Child,
    pub(super) asks: Option<std::process::ChildStdin>,
    pub(super) asked: u64,
    pub(super) frames: Arc<AtomicU64>,
    pub(super) reached: Arc<AtomicU64>,
    pub(super) born: Instant,
    pub(super) window: Arc<Mutex<Option<Heard>>>,
    pub(super) sized: Arc<Mutex<Option<Heard>>>,
    pub(super) outputs: Arc<Mutex<Option<String>>>,
    pub(super) stopped: bool,
    pub(super) lines: Option<JoinHandle<String>>,
    pub(super) errors: Option<JoinHandle<String>>,
}

impl App {
    pub(super) fn start(bach: &mut Child) -> Result<App, String> {
        listening(bach, "before it took Wayland clients")?;
        let this = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
        let child = Command::new(this)
            .arg("wayland-probe")
            .env("XDG_RUNTIME_DIR", RUNTIME)
            .env("WAYLAND_DISPLAY", SOCKET)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start the Wayland client: {e}"))?;
        say("vm-guest: a Wayland client connected to bach");
        Ok(App::around(child))
    }

    pub(super) fn start_with_a_picture_of_the_card(
        bach: &mut Child,
        path: &Path,
    ) -> Result<App, String> {
        listening(bach, "before it took Wayland clients")?;
        let this = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
        let maker = path.with_file_name("examples").join(PICTURE_MAKER);
        let child = Command::new(&maker)
            .arg(this)
            .args(["wayland-probe", "--card"])
            .env("XDG_RUNTIME_DIR", RUNTIME)
            .env("WAYLAND_DISPLAY", SOCKET)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", maker.display()))?;
        say("vm-guest: a Wayland client with a picture of the graphics card started");
        Ok(App::around(child))
    }

    pub(super) fn around(mut child: Child) -> App {
        let frames = Arc::new(AtomicU64::new(0));
        let counted = Arc::clone(&frames);
        let reached = Arc::new(AtomicU64::new(0));
        let marked = Arc::clone(&reached);
        let window = Arc::new(Mutex::new(None));
        let answered = Arc::clone(&window);
        let sized = Arc::new(Mutex::new(None));
        let measured = Arc::clone(&sized);
        let outputs = Arc::new(Mutex::new(None));
        let told = Arc::clone(&outputs);
        let lines = child.stdout.take().map(|out| {
            spawn(move || {
                let mut printed = String::new();
                for line in BufReader::new(out).lines() {
                    let Ok(line) = line else { break };
                    if let Some(count) = probe::frames(&line) {
                        counted.store(count, Ordering::Relaxed);
                    } else if let Some(checkpoint) = probe::reached(&line) {
                        marked.fetch_max(checkpoint, Ordering::AcqRel);
                    } else if let Some(room) = probe::window(&line) {
                        if let Ok(mut window) = answered.lock() {
                            *window = Some((room, Instant::now()));
                        }
                    } else if let Some(size) = probe::sized(&line) {
                        if let Ok(mut sized) = measured.lock() {
                            *sized = Some((size, Instant::now()));
                        }
                    } else if let Some(seen) = probe::outputs(&line) {
                        if let Ok(mut outputs) = told.lock() {
                            *outputs = Some(seen);
                        }
                    } else {
                        printed.push_str(&line);
                        printed.push('\n');
                    }
                }
                printed
            })
        });
        let errors = child.stderr.take().map(drain);
        let asks = child.stdin.take();
        App {
            child,
            asks,
            asked: 0,
            frames,
            reached,
            born: Instant::now(),
            window,
            sized,
            outputs,
            stopped: false,
            lines,
            errors,
        }
    }

    pub(super) fn answered(&mut self, what: &str) -> Result<(), String> {
        let lost = || format!("the Wayland client lost bach when {what}");
        if self.gone()? {
            return Err(lost());
        }
        self.asked += 1;
        let checkpoint = self.asked;
        let asks = self
            .asks
            .as_mut()
            .ok_or("the Wayland client cannot be asked anything")?;
        let written = writeln!(asks, "{}{checkpoint}", probe::ASK).and_then(|()| asks.flush());
        if let Err(error) = written {
            if error.kind() == std::io::ErrorKind::BrokenPipe || self.gone()? {
                return Err(lost());
            }
            return Err(format!(
                "the Wayland client could not be asked after {what}: {error}"
            ));
        }
        let started = Instant::now();
        loop {
            if self.gone()? {
                return Err(lost());
            }
            if self.reached.load(Ordering::Acquire) >= checkpoint {
                say(&format!(
                    "vm-guest: {what}: the Wayland client is still answered ({} frames)",
                    self.frames.load(Ordering::Relaxed)
                ));
                return Ok(());
            }
            if started.elapsed() >= ANSWERED_WITHIN {
                return Err(format!(
                    "the Wayland client got no frame callback for {} s after {what}",
                    ANSWERED_WITHIN.as_secs()
                ));
            }
            sleep(POLL);
        }
    }

    pub(super) fn frames_in(&mut self, stretch: Duration) -> Result<(u64, Duration), String> {
        let (before, started) = (self.frames.load(Ordering::Relaxed), Instant::now());
        sleep(stretch);
        if self.gone()? {
            return Err("the Wayland client lost bach while its frames were counted".into());
        }
        let frames = self.frames.load(Ordering::Relaxed).saturating_sub(before);
        Ok((frames, started.elapsed()))
    }

    pub(super) fn paced_by_a_screen(&mut self) -> Result<(), String> {
        let started = Instant::now();
        loop {
            let (frames, took) = self.frames_in(PACED_FOR)?;
            let (told, least) = (took.as_millis(), least_in(took));
            if u128::from(frames) >= least {
                say(&format!(
                    "vm-guest: the screen that shows the Wayland client had it draw {frames} times in {told} ms"
                ));
                return Ok(());
            }
            if started.elapsed() >= PACED_WITHIN {
                return Err(format!(
                    "the Wayland client on a lit screen was asked to draw only {frames} times in {told} ms, not at least {least}"
                ));
            }
        }
    }

    pub(super) fn rests_while_unseen(&mut self) -> Result<(), String> {
        self.answered("every screen was switched off")?;
        let (frames, took) = self.frames_in(PACED_FOR)?;
        let most = u64::try_from(took.as_millis() / REST.as_millis())
            .unwrap_or(u64::MAX)
            .saturating_add(REST_SPARE);
        if frames > most {
            return Err(format!(
                "with every screen off the Wayland client was asked to draw {frames} times in {} ms, not at most {most}",
                took.as_millis()
            ));
        }
        say(&format!(
            "vm-guest: with every screen off the Wayland client was asked to draw {frames} times in {} ms",
            took.as_millis()
        ));
        Ok(())
    }

    pub(super) fn window_answered(&mut self) -> Result<(), String> {
        let born = self.born;
        self.window_told(ROOM_OF_A_SCREEN, "of a lit screen", born)
    }

    pub(super) fn window_told(
        &mut self,
        wanted: (u32, u32),
        what: &str,
        since: Instant,
    ) -> Result<(), String> {
        let heard = Arc::clone(&self.window);
        self.told_in(&heard, "room", wanted, what, since, false)
    }

    pub(super) fn window_sized(
        &mut self,
        wanted: (u32, u32),
        what: &str,
        since: Instant,
    ) -> Result<(), String> {
        let heard = Arc::clone(&self.sized);
        self.told_in(&heard, "size", wanted, what, since, false)
    }

    pub(super) fn window_sized_anew(
        &mut self,
        wanted: (u32, u32),
        what: &str,
        since: Instant,
    ) -> Result<(), String> {
        let heard = Arc::clone(&self.sized);
        self.told_in(&heard, "size", wanted, what, since, true)
    }

    pub(super) fn told_in(
        &mut self,
        heard: &Mutex<Option<Heard>>,
        word: &str,
        (width, height): (u32, u32),
        what: &str,
        since: Instant,
        fresh: bool,
    ) -> Result<(), String> {
        let late = format!(
            "the Wayland client's window got no answer for {} s",
            ANSWERED_WITHIN.as_secs()
        );
        loop {
            let heard = *heard
                .lock()
                .map_err(|_| "the Wayland client's lines cannot be read".to_string())?;
            let over = since.elapsed() > ANSWERED_WITHIN;
            match heard {
                Some((room, at))
                    if room == (width, height)
                        && at.duration_since(since) <= ANSWERED_WITHIN
                        && (!fresh || at >= since) =>
                {
                    say(&format!(
                        "vm-guest: the Wayland client's window was told the {word} {what} ({width}x{height})"
                    ));
                    return Ok(());
                }
                Some(((told_width, told_height), _))
                    if over && (told_width, told_height) != (width, height) =>
                {
                    return Err(format!(
                        "the Wayland client's window was told a {word} of {told_width}x{told_height}, not the {width}x{height} {what}"
                    ));
                }
                _ if over => return Err(late),
                _ => {}
            }
            if self.gone()? {
                return Err(
                    "the Wayland client lost bach before its window was answered".to_string(),
                );
            }
            sleep(POLL);
        }
    }

    pub(super) fn outputs_told(&mut self, expected: &str) -> Result<(), String> {
        let started = Instant::now();
        loop {
            let heard = self
                .outputs
                .lock()
                .map_err(|_| "the Wayland client's lines cannot be read".to_string())?
                .clone();
            if heard.as_deref() == Some(expected) {
                say(&format!(
                    "vm-guest: the Wayland client was told the outputs {expected}"
                ));
                return Ok(());
            }
            if started.elapsed() > ANSWERED_WITHIN || self.gone()? {
                let heard = heard.unwrap_or_else(|| String::from("nothing"));
                return Err(format!(
                    "the Wayland client was told the outputs {heard}, not {expected}"
                ));
            }
            sleep(POLL);
        }
    }

    pub(super) fn gone(&mut self) -> Result<bool, String> {
        self.child
            .try_wait()
            .map(|status| status.is_some())
            .map_err(|e| format!("cannot check on the Wayland client: {e}"))
    }

    pub(super) fn stop(mut self) -> Result<(), String> {
        match self.end() {
            Some(Ok(status)) if status.signal() == Some(KILLED) => Ok(()),
            Some(Ok(status)) => Err(format!(
                "the Wayland client stopped by itself after the last step ({status})"
            )),
            Some(Err(error)) => Err(format!("cannot stop the Wayland client: {error}")),
            None => Err("the Wayland client was already stopped".to_string()),
        }
    }

    pub(super) fn end(&mut self) -> Option<std::io::Result<ExitStatus>> {
        if self.stopped {
            return None;
        }
        self.stopped = true;
        self.asks = None;
        let _ = self.child.kill();
        let status = self.child.wait();
        let printed = format!(
            "{}{}",
            collect(self.lines.take()),
            collect(self.errors.take())
        );
        for line in printed.lines() {
            say(&format!("wayland-probe| {line}"));
        }
        Some(status)
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.end();
    }
}
