use super::*;

pub(super) const STATE: &str = "/run/bach-vm-state";
pub(super) const CACHE: &str = "/run/bach-vm-cache";
pub(super) const ASKS_LATE: &str = "import socket, sys, time\nasker = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)\nasker.settimeout(2)\nasker.connect(sys.argv[1])\ntime.sleep(0.3)\nasker.sendall(b'status\\n')\nanswer = b''\nwhile True:\n    more = asker.recv(65536)\n    if not more:\n        break\n    answer += more\nprint('answered' if answer.endswith(b'end of status\\n') else 'cut short')";
pub(super) const DEAF_FOR: Duration = Duration::from_secs(3);
pub(super) const SEAT_PROGRAM: &str = "seatd";
pub const STALL_UNSEEN: &str =
    "bach did not notice that its main loop stood still while the seat did not answer";
pub const STALL_UNNAMED: &str =
    "bach did not say that its main loop stood still while asking the seat";
pub const STALL_UNENDED: &str = "bach did not say that its main loop turns again";
pub(super) const CARD_WENT: &str = "is gone; going on without screens";
pub const LATE_UNANSWERED: &str =
    "bach did not answer a status question that came a moment after its asker connected";
pub(super) const NO_SEAT: &str = "/run/bach-vm-no-seat";
pub(super) const NO_SEAT_REMARK: &str = "bach: cannot take over the seat";
pub(super) const SHUTDOWN: Duration = Duration::from_secs(10);
pub(super) struct Session {
    pub(super) status: Result<ExitStatus, String>,
    pub(super) printed: String,
    pub(super) problem: Option<String>,
}

#[derive(PartialEq, Eq)]
pub(super) enum Ending {
    Signal(&'static str),
    Logout,
    LogoutMenu,
    TimeLimit,
}

pub(super) fn session(
    bach: &Path,
    seconds: u64,
    ending: Ending,
    bus: &str,
    exercise: impl FnOnce(&mut Child) -> Result<(), String>,
) -> Result<Session, String> {
    session_told(bach, &[], &[], seconds, ending, bus, exercise)
}

pub(super) fn session_told(
    bach: &Path,
    more: &[&str],
    told: &[(&str, &str)],
    seconds: u64,
    ending: Ending,
    bus: &str,
    exercise: impl FnOnce(&mut Child) -> Result<(), String>,
) -> Result<Session, String> {
    let seconds = starting::lifetime(seconds, &ending);
    if !Path::new(SETTINGS_HOME).join("bach/config.kdl").exists() {
        write_settings(NO_MANAGER)?;
    }
    let mut command = how_bach_starts(bach, more, seconds, bus);
    command.envs(told.iter().copied());
    session_of(command, seconds, ending, exercise)
}

pub(super) fn how_bach_starts(bach: &Path, more: &[&str], seconds: u64, bus: &str) -> Command {
    let mut command = Command::new(bach);
    command
        .args(["--tty", "--for", &seconds.to_string()])
        .args(more)
        .env("LIBSEAT_BACKEND", "seatd")
        .env("XDG_CONFIG_HOME", SETTINGS_HOME)
        .env("DBUS_SYSTEM_BUS_ADDRESS", bus)
        .env("XDG_RUNTIME_DIR", RUNTIME)
        .env("XDG_STATE_HOME", STATE)
        .env("XDG_CACHE_HOME", CACHE)
        .env("PATH", x11::path());
    command
}

pub(super) fn session_of(
    mut command: Command,
    seconds: u64,
    ending: Ending,
    exercise: impl FnOnce(&mut Child) -> Result<(), String>,
) -> Result<Session, String> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", command.get_program().display()))?;
    let started = Instant::now();
    let stdout = child.stdout.take().map(drain);
    let stderr = child.stderr.take().map(drain);
    let socket = Path::new(RUNTIME).join(SOCKET);
    let exercised = starting::started(&mut child, &socket, starting::STARTS_WITHIN)
        .map(starting::say_when_slow)
        .and_then(|()| exercise(&mut child));
    let mut problem = match (exercised, plain(child.id())) {
        (Ok(()), rights) => rights.err(),
        (Err(problem), Ok(())) => Some(problem),
        (Err(problem), Err(rights)) => Some(format!("{problem}; {rights}")),
    };
    let signal = match (&problem, &ending) {
        (Some(_), _) => Some("TERM"),
        (None, Ending::Signal(name)) => Some(*name),
        (None, Ending::Logout | Ending::LogoutMenu | Ending::TimeLimit) => None,
    };
    if problem.is_none() && ending == Ending::LogoutMenu {
        problem = logout_menu::picks_logout(Path::new(command.get_program())).err();
    }
    if problem.is_none() && ending == Ending::Logout {
        match bachctl(Path::new(command.get_program()), &["logout"]) {
            Ok(told) => say(&format!("vm-guest: bachctl logout: {}", told.trim_end())),
            Err(why) => problem = Some(why),
        }
    }
    let deadline = match signal {
        Some(name) => {
            let sent = send(child.id(), name);
            if let Err(unsent) = sent {
                say(&format!("vm-guest: {unsent}"));
            }
            Instant::now() + SHUTDOWN
        }
        None if ending != Ending::TimeLimit => Instant::now() + SHUTDOWN,
        None => started + Duration::from_secs(seconds) + SHUTDOWN,
    };
    let status = finish(&mut child, deadline);
    let printed = format!("{}{}", collect(stdout), collect(stderr));
    for line in printed.lines() {
        say(&format!("bach| {line}"));
    }
    if let Some(problem) = &problem {
        say(&format!(
            "vm-guest: the bach that said the lines above failed the test: {problem}"
        ));
    }
    Ok(Session {
        status,
        printed,
        problem,
    })
}

pub(super) fn asked(bach: &Path, step: &Step) -> Result<(), String> {
    let (wanted, unwanted): (&[&str], &[&str]) = if step.moves.contains(&Move::CardGone) {
        (
            &["graphics card: none; waiting for one\n", "screens lit: 0\n"],
            &[],
        )
    } else if step.moves.contains(&Move::CardBack) {
        (
            &[
                "graphics card: /dev/dri/card",
                "screens lit: 1\n",
                "session: active\n",
            ],
            &[],
        )
    } else if step.moves == [Move::Away] && step.changes.is_empty() {
        (
            &[
                "session: switched away\n",
                "screens lit: 0\n",
                ": not shown while the session is away\n",
            ],
            &[": lit at "],
        )
    } else if step.moves == [Move::Home] {
        (&["session: active\n", "screens lit: 1\n", ": lit at "], &[])
    } else {
        return Ok(());
    };
    let started = Instant::now();
    loop {
        let status = status(bach)?;
        let missing = unsaid(&status, wanted);
        let said: Vec<&str> = unwanted
            .iter()
            .filter(|line| status.contains(*line))
            .copied()
            .collect();
        if missing.is_empty() && said.is_empty() {
            say(&format!("vm-guest: {}: bachctl status agrees", step.what));
            return Ok(());
        }
        if started.elapsed() >= ANSWERED_WITHIN {
            return Err(format!(
                "when {}, the status does not say {missing:?} or says {said:?}:\n{status}",
                step.what
            ));
        }
        sleep(POLL);
    }
}

pub(super) fn asks_late() -> Result<(), String> {
    let socket = Path::new(RUNTIME).join(format!("bach-{SOCKET}.sock"));
    let told = Command::new("python3")
        .args(["-c", ASKS_LATE])
        .arg(&socket)
        .output()
        .map_err(|e| format!("cannot start python3: {e}"))?;
    if String::from_utf8_lossy(&told.stdout).trim() == "answered" {
        say("vm-guest: a status question that came late was answered");
        Ok(())
    } else {
        Err(format!(
            "{LATE_UNANSWERED}: {} {}",
            String::from_utf8_lossy(&told.stdout).trim(),
            String::from_utf8_lossy(&told.stderr).trim()
        ))
    }
}

pub(super) fn take_the_card_away() -> Result<(), String> {
    write(&PathBuf::from(DEVICE).join("enabled"), "0")?;
    let started = Instant::now();
    while !cards()?.is_empty() {
        if started.elapsed() >= SETTLE {
            return Err("the graphics card did not go away".to_string());
        }
        sleep(POLL);
    }
    Ok(())
}

pub(super) fn listening(bach: &mut Child, when: &str) -> Result<(), String> {
    let socket = Path::new(RUNTIME).join(SOCKET);
    let started = Instant::now();
    while !socket.exists() {
        if exited(bach)? {
            return Err(format!("bach stopped {when}"));
        }
        if started.elapsed() >= SETTLE {
            return Err(format!(
                "bach opened no Wayland socket at {}",
                socket.display()
            ));
        }
        sleep(POLL);
    }
    Ok(())
}

pub(super) fn ends_by_itself(
    bach: &Path,
    told: &[(&str, &str)],
) -> Result<(Option<i32>, String), String> {
    let mut child = Command::new(bach)
        .args(["--tty", "--for", &SHORT_RUN.to_string()])
        .env("LIBSEAT_BACKEND", "seatd")
        .envs(told.iter().copied())
        .env("XDG_CONFIG_HOME", SETTINGS_HOME)
        .env("DBUS_SYSTEM_BUS_ADDRESS", NO_BUS)
        .env("XDG_RUNTIME_DIR", RUNTIME)
        .env("XDG_STATE_HOME", STATE)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", bach.display()))?;
    let stdout = child.stdout.take().map(drain);
    let stderr = child.stderr.take().map(drain);
    let status = finish(
        &mut child,
        Instant::now() + Duration::from_secs(SHORT_RUN) + SHUTDOWN,
    );
    let printed = format!("{}{}", collect(stdout), collect(stderr));
    for line in printed.lines() {
        say(&format!("bach| {line}"));
    }
    Ok((status?.code(), printed))
}

pub(super) fn turned_away(bach: &Path) -> Result<Vec<String>, String> {
    let (code, printed) = ends_by_itself(bach, &[("SEATD_SOCK", NO_SEAT)])?;
    let mut problems = refused(code, &printed);
    problems.extend(left_behind());
    if problems.is_empty() {
        say("vm-guest: bach starts where no seat answers: it says so and ends with a failure");
    }
    Ok(problems)
}

pub fn refused(code: Option<i32>, printed: &str) -> Vec<String> {
    let mut problems = Vec::new();
    match code {
        Some(1) => {}
        Some(0) => problems.push("bach claimed success where no seat answers".to_string()),
        Some(other) => problems.push(format!(
            "bach ended with {other} where no seat answers, not with 1"
        )),
        None => problems.push("bach was ended by a signal where no seat answers".to_string()),
    }
    if !printed.lines().any(|line| line.starts_with(NO_SEAT_REMARK)) {
        problems.push("bach did not say that it cannot take over the seat".to_string());
    }
    problems
}

pub(super) fn ended(session: Result<Session, String>, ending: &str) -> Vec<String> {
    let over = session.is_ok();
    let mut problems = complaints(session, ending);
    if over {
        problems.extend(left_behind());
    }
    problems
}

pub(super) fn plain(bach: u32) -> Result<(), String> {
    let path = format!("/proc/{bach}/status");
    let status = fs::read_to_string(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
    match administers(&status) {
        Some(false) => Ok(()),
        Some(true) => Err("bach kept the rights of an administrator".to_string()),
        None => Err(format!("{path} does not show the rights of bach")),
    }
}

pub(super) fn complaints(session: Result<Session, String>, ending: &str) -> Vec<String> {
    let session = match session {
        Ok(session) => session,
        Err(problem) => return vec![problem],
    };
    let ending = if session.problem.is_some() {
        "a stop signal"
    } else {
        ending
    };
    let mut problems: Vec<String> = session.problem.into_iter().collect();
    match session.status {
        Ok(status) if status.success() => {}
        Ok(status) => problems.push(format!("bach exited with {status}")),
        Err(problem) => problems.push(problem),
    }
    problems.extend(unclean(&session.printed, ending));
    problems
}

pub(super) fn take(step: &Step, home: u32, child: &mut Child) -> Result<(), String> {
    plug(step.changes)?;
    let bach = child.id();
    let moved = step.moves.iter().try_for_each(|made| match made {
        Move::Away => switch(home.saturating_add(1)),
        Move::Home => switch(home),
        Move::Freeze => freeze(bach),
        Move::Thaw => send(bach, "CONT"),
        Move::Given => owned(true),
        Move::Taken => owned(false),
        Move::CardGone => write(&PathBuf::from(DEVICE).join("enabled"), "0"),
        Move::CardBack => write(&PathBuf::from(DEVICE).join("enabled"), "1"),
        Move::SeatDeaf => seat_program().and_then(|seat| send(seat, "STOP")),
        Move::SeatHears => {
            sleep(DEAF_FOR);
            seat_program().and_then(|seat| send(seat, "CONT"))
        }
    });
    if moved.is_err() && step.moves.iter().any(|made| matches!(made, Move::Freeze)) {
        let _ = send(bach, "CONT");
    }
    if moved.is_err() && step.moves.iter().any(|made| matches!(made, Move::SeatDeaf)) {
        let _ = seat_program().and_then(|seat| send(seat, "CONT"));
    }
    moved?;
    sleep(STEADY);
    reach(step, child)
}

pub(super) fn seat_program() -> Result<u32, String> {
    let running = fs::read_dir("/proc").map_err(|e| format!("cannot read /proc: {e}"))?;
    running
        .flatten()
        .filter_map(|entry| {
            let process: u32 = entry.file_name().to_str()?.parse().ok()?;
            let name = fs::read_to_string(entry.path().join("comm")).ok()?;
            (name.trim_end() == SEAT_PROGRAM).then_some(process)
        })
        .min()
        .ok_or_else(|| format!("no {SEAT_PROGRAM} is running"))
}

pub fn stood_still(printed: &str) -> Vec<String> {
    const STOOD: &str = "the main loop has not turned for";
    let since = printed
        .rsplit_once(CARD_WENT)
        .map_or(printed, |(_, after)| after);
    let mut problems = Vec::new();
    let seat = since
        .lines()
        .position(|line| line.contains(STOOD) && line.contains("while asking the seat"));
    let any = since.lines().position(|line| line.contains(STOOD));
    match (seat, any) {
        (Some(_), _) => {}
        (None, Some(_)) => problems.push(STALL_UNNAMED.to_string()),
        (None, None) => problems.push(STALL_UNSEEN.to_string()),
    }
    let from = seat.or(any).unwrap_or(0);
    if !since
        .lines()
        .skip(from)
        .any(|line| line.contains("the main loop turns again"))
    {
        problems.push(STALL_UNENDED.to_string());
    }
    problems
}

pub(super) fn send(process: u32, name: &str) -> Result<(), String> {
    let mut kill = Command::new("kill");
    kill.args([&format!("-{name}"), &process.to_string()]);
    quiet(kill.stderr(Stdio::null()))
}

pub(super) fn freeze(process: u32) -> Result<(), String> {
    send(process, "STOP")?;
    let started = Instant::now();
    while !frozen(process) {
        if started.elapsed() >= SETTLE {
            return Err(format!(
                "process {process} did not come to a halt when it was told to"
            ));
        }
        sleep(POLL);
    }
    Ok(())
}

pub(super) fn frozen(process: u32) -> bool {
    let Ok(threads) = fs::read_dir(format!("/proc/{process}/task")) else {
        return false;
    };
    let states: Vec<Option<char>> = threads
        .flatten()
        .map(|thread| {
            fs::read_to_string(thread.path().join("stat"))
                .ok()
                .and_then(|stat| state(&stat))
        })
        .collect();
    !states.is_empty() && states.iter().all(|state| *state == Some('T'))
}

pub fn state(stat: &str) -> Option<char> {
    stat.rsplit_once(')')?
        .1
        .split_whitespace()
        .next()?
        .chars()
        .next()
}

pub(super) fn owned(wanted: bool) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let found = read_debug("clients").map(|text| mastered(&text));
        match found {
            Ok(Some(found)) if found == wanted => return Ok(()),
            _ if started.elapsed() < SETTLE => sleep(POLL),
            Ok(Some(_)) if wanted => {
                return Err("the seat did not give the display back".to_string());
            }
            Ok(Some(_)) => return Err("the seat did not take the display away".to_string()),
            Ok(None) => {
                return Err("the kernel does not show who owns the display".to_string());
            }
            Err(problem) => return Err(problem),
        }
    }
}

pub fn mastered(clients: &str) -> Option<bool> {
    let mut lines = clients.lines();
    let column = lines
        .next()?
        .split_whitespace()
        .position(|title| title == "master")?;
    Some(lines.any(|line| line.split_whitespace().nth(column) == Some("y")))
}

pub(super) fn reach(step: &Step, child: &mut Child) -> Result<(), String> {
    let started = Instant::now();
    loop {
        if exited(child)? {
            return Err(format!("bach stopped when {}", step.what));
        }
        let Some(wanted) = step.lit else {
            say(&format!("vm-guest: {}: bach keeps running", step.what));
            return Ok(());
        };
        let seen = read_state()
            .map(|text| parse_state(&text))
            .and_then(|state| {
                let names = on_card(&state, wanted)?;
                shows(&state, &names).map(|()| names)
            });
        match seen {
            Ok(names) => {
                say(&format!("vm-guest: {}: lit {names:?}", step.what));
                return Ok(());
            }
            Err(problem) if started.elapsed() >= SETTLE => {
                return Err(format!("when {}: {problem}", step.what));
            }
            Err(_) => sleep(POLL),
        }
    }
}

pub(super) fn finish(child: &mut Child, deadline: Instant) -> Result<ExitStatus, String> {
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|e| format!("cannot check on bach: {e}"))?
        {
            return Ok(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "bach was still running {} seconds after it should have stopped, so it was killed",
                SHUTDOWN.as_secs()
            ));
        }
        sleep(POLL);
    }
}

pub(super) fn lines_of(out: Option<impl Read + Send + 'static>, most: usize) -> Receiver<String> {
    let (tell, lines) = sync_channel(most);
    if let Some(out) = out {
        spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tell.send(line).is_err() {
                    return;
                }
            }
        });
    }
    lines
}

pub(super) fn drain(mut pipe: impl Read + Send + 'static) -> JoinHandle<String> {
    spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

pub(super) fn collect(reader: Option<JoinHandle<String>>) -> String {
    reader
        .and_then(|reader| reader.join().ok())
        .unwrap_or_default()
}

pub(super) fn exited(child: &mut Child) -> Result<bool, String> {
    child
        .try_wait()
        .map(|status| status.is_some())
        .map_err(|e| format!("cannot check on bach: {e}"))
}
