use super::*;

pub const FIRST_PROBLEM: &str = "--first-problem";
pub(super) const LOADED_LATER: &str = "libwayland-client.so.0";
pub(super) const SLEEP_RUN: u64 = 20;
pub(super) const LIMITED_RUN: u64 = SLEEP_RUN + starting::STARTS_WITHIN.as_secs();
pub(super) const CALLED_OFF_RUN: u64 = 40;
pub(super) const ASLEEP: u64 = 5;
pub(super) const SLEPT_AT_LEAST: Duration = Duration::from_secs(2);
pub(super) const ROOT: &str = "/run/bach-vm";
pub(super) const BACH_IN_MEMORY: &str = "/bin/bach";
pub(super) const SEATD_IN_MEMORY: &str = "/bin/seatd";
pub(super) const SHARED: [&str; 1] = ["/usr/share/libinput"];
pub(super) const ACCOUNTS: [(&str, &str); 2] = [
    ("/etc/passwd", "root:x:0:0:root:/:/bin/false\n"),
    ("/etc/group", "root:x:0:\n"),
];
pub(super) const BUS_ADDRESS: &str = "unix:path=/run/bach-vm-bus";
pub(super) const BUS_SOCKET: &str = "/run/bach-vm-bus";
pub(super) const BUS_CONFIG: &str = "/etc/bach-vm-bus.conf";
pub(super) const BUS_CONFIG_BEFORE_MEMORY: &str = "/run/bach-vm-bus.conf";
pub(super) const DBUS_IN_MEMORY: &str = "/bin/dbus-daemon";
pub(super) const TERMINALS: &str = "/dev/pts";
pub(super) const ALARM: &str = "/sys/class/rtc/rtc0/wakealarm";
pub(super) const POWER: &str = "/sys/power/state";
pub(super) const WRITES_BEFORE_A_SLEEP: &str = "/sys/power/sync_on_suspend";
pub(super) const MODULE_LOADER: &str = "/proc/sys/kernel/modprobe";
pub(super) const SLEPT_REMARK: &str = "the machine slept without a notice from logind";
pub(super) const LIT_THREE_TIMES: &str = "screens lit since the start: 3;";
pub(super) const HEARS_THE_PLUG_FOR: Duration = Duration::from_secs(1);
pub(super) const CHANGE_HEARD: &str = "udev";
pub(super) const LISTENING: &str = "listening to logind for sleep and wake-up";
pub(super) const UNEXPECTED: [(&str, &str); 4] = [
    (
        "the machine slept without a notice from logind",
        "bach took the announced sleep for one that nobody announced",
    ),
    (
        "the machine woke up and logind did not say so",
        "bach did not hear the wake-up notice",
    ),
    ("cannot hear logind", "bach lost the stand-in logind"),
    (
        "the screens may still be lit",
        "bach was refused the wait before a sleep",
    ),
];
pub(super) const AFTER_SLEEP: Step = Step {
    what: "the machine slept and woke up with nobody announcing it",
    changes: &[],
    moves: &[],
    lit: Some(&[1]),
};
pub(super) const SLEEP_CALLED_OFF: Step = Step {
    what: "logind announced a sleep that never came, and then the wake-up",
    changes: &[],
    moves: &[],
    lit: Some(&[1]),
};
pub(super) const WITH_LOGIND: Step = Step {
    what: "bach starts where a logind answers",
    changes: &[],
    moves: &[],
    lit: Some(&[1, 2]),
};
pub(super) const AFTER_NOTICE: Step = Step {
    what: "the machine slept and logind announced the wake-up",
    changes: &[],
    moves: &[],
    lit: Some(&[1]),
};
pub fn words_after_the_sleep(part: Part, first_problem: bool) -> Vec<&'static str> {
    let bach = match part {
        Part::Login => login::BACH_IN_MEMORY,
        _ => BACH_IN_MEMORY,
    };
    let mut words = vec!["vm-guest", bach, part.word()];
    words.extend(first_problem.then_some(FIRST_PROBLEM));
    words
}

pub(super) struct Memory {
    pub(super) root: &'static Path,
    pub(super) folders: Vec<PathBuf>,
}

impl Memory {
    pub(super) fn new() -> Result<Memory, String> {
        let root = Path::new(ROOT);
        fs::create_dir_all(root).map_err(|e| format!("cannot create {ROOT}: {e}"))?;
        mount("tmpfs", ROOT)?;
        Ok(Memory {
            root,
            folders: Vec::new(),
        })
    }

    pub(super) fn takes(&mut self, program: &Path, name: &str) -> Result<(), String> {
        self.takes_to(program, &Path::new("/bin").join(name))
    }

    pub(super) fn takes_to(&mut self, program: &Path, to: &Path) -> Result<(), String> {
        place(self.root, program, to)?;
        self.takes_what_it_needs(program)
    }

    pub(super) fn takes_what_it_needs(&mut self, program: &Path) -> Result<(), String> {
        place_what_it_needs(self.root, program, &mut self.folders)
    }

    pub(super) fn beside_the_libraries(&self, file: &str) -> Result<PathBuf, String> {
        self.folders
            .iter()
            .map(|folder| folder.join(file))
            .find(|library| library.is_file())
            .ok_or_else(|| format!("{file} is in none of {:?}", self.folders))
    }

    pub(super) fn begins(self, words: &[&str]) -> Result<(), String> {
        let root = self.root;
        for (how, folder) in [
            ("--bind", "/proc"),
            ("--rbind", "/sys"),
            ("--bind", "/dev"),
            ("--bind", TERMINALS),
            ("--bind", "/run"),
        ] {
            let inside = inside(root, Path::new(folder));
            fs::create_dir_all(&inside)
                .map_err(|e| format!("cannot create {}: {e}", inside.display()))?;
            quiet(Command::new("mount").arg(how).arg(folder).arg(&inside))?;
        }
        let libraries = std::env::join_paths(self.folders)
            .map_err(|e| format!("cannot list the libraries: {e}"))?;
        write(Path::new(MODULE_LOADER), "\n")?;
        chroot(root).map_err(|e| format!("cannot make {ROOT} the root folder: {e}"))?;
        std::env::set_current_dir("/").map_err(|e| format!("cannot enter the new root: {e}"))?;
        let failure = Command::new("/bin/xtask")
            .args(words)
            .env(IN_MEMORY, "1")
            .env("PATH", "/bin")
            .env("LD_LIBRARY_PATH", libraries)
            .exec();
        Err(format!("cannot start again from memory: {failure}"))
    }
}

pub(super) fn into_memory(bach: &Path, part: Part, first_problem: bool) -> Result<(), String> {
    let mut memory = Memory::new()?;
    let this = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    memory.takes(&this, "xtask")?;
    for name in ["seatd", "kill"] {
        memory.takes(&installed(name)?, name)?;
    }
    for (file, text) in ACCOUNTS {
        write_inside(memory.root, file, text)?;
    }
    if part == Part::Login {
        login::goes_along(&mut memory, bach)?;
    } else {
        memory.takes(bach, "bach")?;
        memory.takes(&bach.with_file_name("bach-guard"), "bach-guard")?;
        memory.takes(&bach.with_file_name("bachctl"), "bachctl")?;
    }
    if part == Part::Announced {
        memory.takes(&installed("dbus-daemon")?, "dbus-daemon")?;
        write_inside(memory.root, BUS_CONFIG, &crate::logind::config(BUS_ADDRESS))?;
    }
    let loaded = memory.beside_the_libraries(LOADED_LATER)?;
    memory.takes_to(&loaded, &loaded)?;
    for shared in SHARED.map(Path::new) {
        if shared.is_dir() {
            place_all(memory.root, shared)?;
        }
    }
    memory.begins(&words_after_the_sleep(part, first_problem))
}

pub(super) fn through_a_sleep(announced: bool) -> Result<(), String> {
    let seatd = seat(Path::new(SEATD_IN_MEMORY), "root")?;
    let problems = if announced {
        announced_sleep()
    } else {
        unannounced_sleep()
    };
    stop(seatd);
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

pub(super) fn unannounced_sleep() -> Vec<String> {
    let bach = Path::new(BACH_IN_MEMORY);
    if let Err(problem) = asleep::prepared() {
        return vec![problem];
    }
    let mut slept = false;
    let run = session(bach, SLEEP_RUN, Ending::Signal("TERM"), NO_BUS, |child| {
        reach(&SECOND_START, child)?;
        nap()?;
        slept = true;
        reach(&AFTER_SLEEP, child)?;
        asleep::locked_after(bach, None, true, AFTER_SLEEP.what).map(drop)
    });
    let mut problems = Vec::new();
    if let Ok(session) = &run {
        problems.extend(unwoken(slept, &session.printed));
    }
    problems.extend(ended(run, "a stop signal"));
    if slept {
        problems.extend(asleep::since_the_login(bach));
    }
    problems
}

pub(super) fn announced_sleep() -> Vec<String> {
    let _ = fs::remove_file(BUS_SOCKET);
    let bus = match Bus::start(Path::new(DBUS_IN_MEMORY), Path::new(BUS_CONFIG)) {
        Ok(bus) => bus,
        Err(problem) => return vec![problem],
    };
    let logind = match StandIn::start(BUS_ADDRESS) {
        Ok(logind) => logind,
        Err(problem) => {
            bus.stop();
            return vec![problem];
        }
    };
    let bach = Path::new(BACH_IN_MEMORY);
    if let Err(problem) = asleep::prepared() {
        bus.stop();
        return vec![problem];
    }
    let run = session(bach, LIMITED_RUN, Ending::TimeLimit, BUS_ADDRESS, |child| {
        reach(&WITH_LOGIND, child)?;
        let lock = waiting_at_start(&logind, SETTLE, STEADY)?;
        lets_sleep(&logind, &lock, LET_GO_WITHIN)?;
        shows(&parse_state(&read_state()?), &[])
            .map_err(|problem| format!("when bach let the sleep go ahead: {problem}"))?;
        say("vm-guest: logind announced a sleep: every screen was off when bach let it go ahead");
        let before = changes_heard()?;
        plug(&DOCK_GONE)?;
        hears_a_change(before)?;
        sleep(HEARS_THE_PLUG_FOR);
        shows(&parse_state(&read_state()?), &[]).map_err(|problem| {
            format!("when a screen was unplugged after bach let the sleep go ahead: {problem}")
        })?;
        say("vm-guest: a screen was unplugged before the sleep and bach lit nothing");
        nap()?;
        no_more(&logind, "between the sleep notice and the wake-up notice")?;
        logind.announce(false)?;
        reach(&AFTER_NOTICE, child)?;
        asleep::locked_after(bach, None, false, AFTER_NOTICE.what)?;
        let _again = waiting_after_wake(&logind, SETTLE, STEADY)?;
        say("vm-guest: bach asked logind to wait for it again after the wake-up");
        Ok(())
    });
    bus.stop();
    let mut problems = Vec::new();
    if let Ok(session) = &run
        && session.problem.is_none()
    {
        problems.extend(unheard(&session.printed));
    }
    problems.extend(ended(run, "the time limit"));
    problems
}

pub(super) fn changes_heard() -> Result<usize, String> {
    fs::read_to_string(BLACK_BOX)
        .map(|recording| heard_changes(&recording))
        .map_err(|error| format!("cannot read the black box {BLACK_BOX}: {error}"))
}

pub fn heard_changes(recording: &str) -> usize {
    recording
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n') && line.split(' ').nth(2) == Some(CHANGE_HEARD))
        .count()
}

pub(super) fn hears_a_change(before: usize) -> Result<(), String> {
    let started = Instant::now();
    while changes_heard()? <= before {
        if started.elapsed() >= SETTLE {
            return Err(
                "bach never heard that a screen was unplugged after it let the sleep go ahead"
                    .to_string(),
            );
        }
        sleep(POLL);
    }
    Ok(())
}

pub fn unheard(printed: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if !printed.contains(LISTENING) {
        problems.push("bach did not find the stand-in logind".to_string());
    }
    for (remark, problem) in UNEXPECTED {
        if printed.contains(remark) {
            problems.push(problem.to_string());
        }
    }
    if !printed.contains(asleep::GOES) {
        problems.push("bach did not lock the session for the announced sleep".to_string());
    }
    if !printed.contains(LIT_THREE_TIMES) {
        problems
            .push("bach did not light the screen that stayed afresh after the sleep".to_string());
    }
    problems
}

pub fn unwoken(slept: bool, printed: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if !slept {
        return problems;
    }
    if !printed.contains(SLEPT_REMARK) {
        problems.push("bach did not notice that the machine slept".to_string());
    }
    if !printed.contains(asleep::SLEPT) {
        problems.push("bach did not lock the session once it noticed the sleep".to_string());
    }
    if !printed.contains(LIT_TWICE) {
        problems.push("bach did not light the screen afresh after the sleep".to_string());
    }
    problems
}

pub(super) fn nap() -> Result<(), String> {
    let before = up()?;
    let started = Instant::now();
    write(Path::new(ALARM), &format!("+{ASLEEP}"))?;
    SLEPT.store(true, Ordering::Relaxed);
    write(Path::new(WRITES_BEFORE_A_SLEEP), "0")?;
    write(Path::new(POWER), "mem")?;
    let slept = asleep(before, up()?, started.elapsed());
    say(&format!(
        "vm-guest: the VM slept for {:.1} seconds",
        slept.as_secs_f32()
    ));
    if slept >= SLEPT_AT_LEAST {
        Ok(())
    } else {
        Err("the VM did not sleep".to_string())
    }
}

pub(super) fn called_off(bach: &Path) -> Result<Vec<String>, String> {
    write_settings(SETTINGS)?;
    plug(SECOND_START.changes)?;
    let _ = fs::remove_file(BUS_SOCKET);
    write(
        Path::new(BUS_CONFIG_BEFORE_MEMORY),
        &crate::logind::config(BUS_ADDRESS),
    )?;
    let bus = Bus::start(
        &installed("dbus-daemon")?,
        Path::new(BUS_CONFIG_BEFORE_MEMORY),
    )?;
    let logind = match StandIn::start(BUS_ADDRESS) {
        Ok(logind) => logind,
        Err(problem) => {
            bus.stop();
            return Err(problem);
        }
    };
    let run = session(
        bach,
        CALLED_OFF_RUN,
        Ending::Signal("TERM"),
        BUS_ADDRESS,
        |child| {
            reach(&SECOND_START, child)?;
            let mut app = App::start(child)?;
            app.window_answered()?;
            window_drawn(bach)?;
            let lock = waiting_at_start(&logind, SETTLE, STEADY)?;
            let before = blobs()?;
            lets_sleep(&logind, &lock, LET_GO_WITHIN)?;
            shows(&parse_state(&read_state()?), &[]).map_err(|problem| {
                format!("when bach let the sleep go ahead that then never came: {problem}")
            })?;
            let mut locker = Lock::start()?;
            locker.heard(
                locker::LOCKED,
                "when it asked for the lock with the screens off for a sleep",
            )?;
            logind.announce(false)?;
            reach(&SLEEP_CALLED_OFF, child).map_err(|problem| {
                format!(
                    "bach did not light its screen again after the sleep that never came: {problem}"
                )
            })?;
            let relit = lock_shown(
                bach,
                LOCK_HELD,
                1,
                locker::PICTURES,
                &[],
                "the screen is lit again after a sleep the session was locked for",
            )?;
            if let Some(problem) = unlocked_since_lit(&relit) {
                return Err(format!(
                    "after a sleep the session was locked for: {problem}"
                ));
            }
            locker.unlock()?;
            app.answered("the session was unlocked after the sleep")?;
            window_drawn(bach)?;
            app.stop()?;
            no_more_blobs(before, SLEEP_CALLED_OFF.what)?;
            say(
                "vm-guest: a sleep was announced and never came: the lock asked meanwhile held from the first frame after the wake-up, and the card holds no more blobs",
            );
            Ok(())
        },
    );
    drop(logind);
    bus.stop();
    let _ = fs::remove_file(BUS_SOCKET);
    Ok(ended(run, "a stop signal"))
}
