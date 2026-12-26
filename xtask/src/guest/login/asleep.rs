use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Duration;

use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
use rustix::net::{RecvFlags, recv};
use rustix::process::{Pid, PidfdFlags, PidfdGetfdFlags, pidfd_getfd, pidfd_open};

use super::super::keyboard::{RUNS_IN, what_it_reads};
use super::super::tried::{runs_on, terminal};
use super::super::{
    Memory, SLEPT_AT_LEAST, freeze, inside, installed, nap, place, place_all, quiet, say, seat,
    send, stop,
};
use super::{
    COMES_WITHIN, Drawn, ENTER, GREETER, GUARD, HEARD_WITHIN, HOME, Keyboard, OWN, PASSWORD,
    PERSON, PROGRAMS, SEATS, SECOND, SESSIONS, STATE, STAYS, Stand, drawn, ends_with_greetd,
    folder, greetds_settings, hears_the_keyboard, kept_nowhere, last_lines, on_the_screens, owned,
    presses, read, recorded, rests, say_what_the_login_did, secret, session_is, started,
    told_of_a_sleep, until, wrote,
};
use crate::greetd;

pub const BACH_IN_MEMORY: &str = "/run/bach-vm-login/bach";
const TOOLS: [&str; 8] = ["sh", "sleep", "id", "tty", "env", "stty", "rm", "mv"];
const CHECKS: &str = "pam_unix.so";
const RUNS: &str = "pam_exec.so";
const MODULES: &str = "/bin/modules";
const KEYMAPS: &str = "/usr/share/X11/xkb";
const SEATD: &str = "/bin/seatd";
const SERVICES: &str = "/etc/pam.d";
const PEOPLE: &str = "/run/bach-vm-people";
const AWAKE: &str = "/run/bach-vm-awake";
const HELD: &str = "/run/bach-vm-held";
const KEY_EVENT: u32 = 24 << 16 | 3;
const UNREAD_MOST: usize = 1 << 18;
const HEARD_MOST: usize = 65_536;
const LOADED_BY_PYTHON: &str = "lib-dynload";
const HOLDS: &str = "holds";
const BEGINS_ANEW: &str = "the computer slept: the login begins anew";
const SLEPT: &str = "The computer slept. Please begin again.";
const TOO_LATE: &str =
    "the session does not begin: the computer slept after the password was given";
const NAME: &str = "Name:";
const SECRET: &str = "Password:";
const NUMBER: &str = "Number:";
const FIRST_SESSION: &str = "1\r";
const OWN_SHELL: &str = "2\r";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Moment {
    Typed,
    Answered,
    Choosing,
    Planned,
    InTheProfile,
}

const MOMENTS: [(Moment, (&str, u32)); 5] = [
    (Moment::Typed, ("typed", 61_990)),
    (Moment::Choosing, ("choosing", 61_991)),
    (Moment::Planned, ("planned", 61_992)),
    (Moment::InTheProfile, ("profile", 61_993)),
    (Moment::Answered, ("answered", 61_994)),
];

fn name_at(moment: Moment) -> &'static str {
    let found = MOMENTS.iter().find(|(one, _)| *one == moment);
    found.map_or("", |(_, (name, _))| name)
}

fn printed_by(name: &str) -> String {
    format!("/run/bach-vm-greetd-{name}")
}

fn home(name: &str) -> PathBuf {
    Path::new(PEOPLE).join(name)
}

pub fn goes_along(memory: &mut Memory, bach: &Path) -> Result<(), String> {
    let folder = Path::new(PROGRAMS);
    let [second, ..] = SECOND;
    for left in [second, "bach-lock"] {
        fs::remove_file(folder.join(left)).map_err(|e| format!("cannot remove {left}: {e}"))?;
    }
    quiet(Command::new("umount").arg(folder.join("bach")))?;
    for name in ["bach", greetd::PROGRAM] {
        place(
            Path::new("/"),
            &bach.with_file_name(name),
            &folder.join(name),
        )?;
    }
    for name in ["bach", GUARD[0], OWN[0], greetd::PROGRAM] {
        memory.takes_what_it_needs(&folder.join(name))?;
    }
    for tool in TOOLS.into_iter().chain([RUNS_IN]) {
        memory.takes(&installed(tool)?, tool)?;
    }
    for file in what_it_reads()? {
        place(memory.root, &file, &file)?;
        if file.ends_with("os.py") {
            let loaded = inside(memory.root, &file.with_file_name(LOADED_BY_PYTHON));
            fs::create_dir_all(&loaded)
                .map_err(|e| format!("cannot create {}: {e}", loaded.display()))?;
        }
        if file.extension().is_some_and(|kind| kind == "so") {
            memory.takes_what_it_needs(&file)?;
        }
    }
    for module in [CHECKS, RUNS] {
        let found = memory.beside_the_libraries(&format!("security/{module}"))?;
        memory.takes_to(&found, &Path::new(MODULES).join(module))?;
    }
    place_all(memory.root, Path::new(KEYMAPS))
}

fn laid_out() -> Result<(), String> {
    let everybody = MOMENTS.map(|(_, person)| person);
    let mut users = format!(
        "root:x:0:0:root:/:/bin/false\n{}:x:{}:{}::{STATE}:/bin/false\n{}:x:{}:{}::{HOME}:/bin/sh\n",
        GREETER.0, GREETER.1, GREETER.1, PERSON.0, PERSON.1, PERSON.1
    );
    let mut groups = format!("root:x:0:\n{SEATS}:x:61989:{},{}\n", GREETER.0, PERSON.0);
    let mut secrets = format!("{}:!:20000:0:99999:7:::\n", GREETER.0);
    for (name, id) in everybody {
        users.push_str(&format!(
            "{name}:x:{id}:{id}::{}:/bin/sh\n",
            home(name).display()
        ));
    }
    for (name, id) in everybody.into_iter().chain([GREETER, PERSON]) {
        groups.push_str(&format!("{name}:x:{id}:\n"));
    }
    for (name, _) in everybody.into_iter().chain([PERSON]) {
        secrets.push_str(&format!("{name}{}\n", secret("")));
    }
    for path in [SERVICES, SESSIONS, STATE, PEOPLE] {
        folder(path)?;
    }
    let etc = Path::new("/etc");
    wrote(&etc.join("passwd"), &users, 0o644)?;
    wrote(&etc.join("group"), &groups, 0o644)?;
    wrote(&etc.join("shadow"), &secrets, 0o600)?;
    let held = format!("{PROGRAMS}/{HOLDS}");
    let service = format!(
        "auth required {MODULES}/{CHECKS}\nauth optional {MODULES}/{RUNS} quiet {held}\naccount required {MODULES}/{CHECKS}\nsession required {MODULES}/{CHECKS}\nsession optional {MODULES}/{RUNS} quiet {held}\n"
    );
    wrote(&Path::new(SERVICES).join("bach-login"), &service, 0o644)?;
    wrote(
        Path::new(&held),
        &format!(
            "#!/bin/sh\ncase \"$PAM_TYPE $PAM_USER\" in\n\"auth {}\" | \"open_session {}\") ;;\n*) exit 0 ;;\nesac\n: >\"{HELD}-$PAM_USER\"\nuntil [ -e {AWAKE} ]; do sleep 0.1; done\n",
            name_at(Moment::Answered),
            name_at(Moment::Planned)
        ),
        0o755,
    )?;
    owned(Path::new(STATE), GREETER, 0o700)?;
    session_is(STAYS)?;
    for person in everybody {
        let home = home(person.0);
        fs::create_dir_all(&home).map_err(|e| format!("cannot create a home: {e}"))?;
        wrote(
            &home.join(".profile"),
            &format!(": >\"$HOME/profile-ran\"\nuntil [ -e {AWAKE} ]; do sleep 0.1; done\n"),
            0o644,
        )?;
        owned(&home, person, 0o700)?;
    }
    Ok(())
}

struct Text {
    moment: Moment,
    name: &'static str,
    greetd: Child,
    terminal: File,
    heard: String,
    kept: String,
}

impl Text {
    fn starts(bach: &Path, moment: Moment, name: &'static str) -> Result<Text, String> {
        let printed = printed_by(name);
        let settings = greetds_settings(&printed, "\"none\"", " --text")?;
        let errors = File::create(&printed).map_err(|e| format!("cannot open {printed}: {e}"))?;
        let (ours, theirs) = terminal()?;
        let cannot = |e: rustix::io::Errno| format!("cannot open a terminal: {e}");
        let flags = fcntl_getfl(&ours).map_err(cannot)?;
        fcntl_setfl(&ours, flags | OFlags::NONBLOCK).map_err(cannot)?;
        let greetd = runs_on(
            Command::new(bach.with_file_name(greetd::PROGRAM)).args(["--config", &settings]),
            theirs,
            Some(errors),
        )?;
        Ok(Text {
            moment,
            name,
            greetd,
            terminal: ours,
            heard: String::new(),
            kept: String::new(),
        })
    }

    fn printed(&self) -> Result<String, String> {
        read(Path::new(&printed_by(self.name)))
    }

    fn hears(&mut self) -> Result<(), String> {
        let mut bytes = [0; 1024];
        loop {
            if self.heard.len() + self.kept.len() > HEARD_MOST {
                return Err(format!(
                    "{} writes more than {HEARD_MOST} bytes to its terminal",
                    self.name
                ));
            }
            match self.terminal.read(&mut bytes) {
                Ok(0) => return Err(format!("the terminal of {} is closed", self.name)),
                Ok(read) => self.heard.push_str(&String::from_utf8_lossy(
                    bytes.get(..read).unwrap_or_default(),
                )),
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(()),
                Err(e) => return Err(format!("the terminal of {} is gone: {e}", self.name)),
            }
        }
    }

    fn asks(&mut self, question: &str, when: &str) -> Result<String, String> {
        let name = self.name;
        let asked = until(COMES_WITHIN, String::new, || {
            self.hears()?;
            Ok(self.heard.trim_end().ends_with(question).then_some(()))
        });
        let heard = std::mem::take(&mut self.heard);
        self.kept.push_str(&heard);
        match asked {
            Ok(()) => Ok(heard),
            Err(why) => Err(format!(
                "{when}: {name} is not asked {question:?} but hears {:?}{why}",
                last_lines(heard.lines())
            )),
        }
    }

    fn types(&mut self, text: &str) -> Result<(), String> {
        self.terminal
            .write_all(text.as_bytes())
            .map_err(|e| format!("cannot type into the terminal of {}: {e}", self.name))
    }

    fn goes_up_to(&mut self, moment: Moment, when: &str) -> Result<(), String> {
        self.asks(NAME, when)?;
        self.types(&format!("{}\r", self.name))?;
        self.asks(SECRET, when)?;
        self.types(PASSWORD)?;
        if moment == Moment::Typed {
            return Ok(());
        }
        self.types("\r")?;
        if moment == Moment::Answered {
            return Ok(());
        }
        self.asks(NUMBER, when)?;
        match moment {
            Moment::Typed | Moment::Answered | Moment::Choosing => Ok(()),
            Moment::Planned => self.types(OWN_SHELL),
            Moment::InTheProfile => self.types(FIRST_SESSION),
        }
    }

    fn has(&self, file: &str) -> bool {
        home(self.name).join(file).exists()
    }

    fn comes_to_its_moment(&mut self) -> Result<(), String> {
        let when = "before the sleep";
        self.goes_up_to(self.moment, when)?;
        let says = || format!("{when}: the session of {} was not on its way", self.name);
        until(HEARD_WITHIN, says, || {
            let is_there = match self.moment {
                Moment::Typed | Moment::Choosing => true,
                Moment::Answered | Moment::Planned => {
                    Path::new(&format!("{HELD}-{}", self.name)).exists()
                }
                Moment::InTheProfile => self.has("profile-ran"),
            };
            Ok(is_there.then_some(()))
        })
    }

    fn begins_again(&mut self) -> Result<(), String> {
        let when = "after the sleep";
        let heard = self.asks(NAME, when)?;
        let (heard, wanted) = match self.moment {
            Moment::Typed | Moment::Answered | Moment::Choosing => (heard, SLEPT),
            Moment::Planned | Moment::InTheProfile => (self.printed()?, TOO_LATE),
        };
        if !heard.contains(wanted) {
            return Err(format!(
                "{when}: {} is not told {wanted:?} but {heard:?}",
                self.name
            ));
        }
        self.types("\r")?;
        self.asks(NAME, "nothing but Enter was typed after the sleep")?;
        let ran = self.has("profile-ran");
        if self.has("began") || ran != (self.moment == Moment::InTheProfile) {
            return Err(format!(
                "{when}: a session of {} began, or its profile ran at the wrong time: {ran}",
                self.name
            ));
        }
        Ok(())
    }

    fn logs_in(&mut self) -> Result<(), String> {
        let when = "a login after the sleep";
        self.types("\r")?;
        self.goes_up_to(Moment::InTheProfile, when)?;
        let says = || format!("{when}: no session of {} began", self.name);
        until(COMES_WITHIN, says, || Ok(self.has("began").then_some(())))?;
        let said = fs::read_to_string(home(self.name).join("said"))
            .map_err(|e| format!("cannot read what the session said: {e}"))?;
        if !said.lines().any(|line| line == self.name) || !self.has("profile-ran") {
            return Err(format!(
                "{when}: the session of {} says {said:?}",
                self.name
            ));
        }
        knows_of_the_sleep(&said, when)?;
        fs::write(home(self.name).join("ends"), "")
            .map_err(|e| format!("cannot end the session: {e}"))?;
        self.asks(NAME, "the session ended")?;
        let printed = self.printed()?;
        if [&self.kept, &printed]
            .iter()
            .any(|text| text.contains(PASSWORD))
        {
            return Err(format!("the login of {} shows the password", self.name));
        }
        Ok(())
    }
}

fn knows_of_the_sleep(said: &str, when: &str) -> Result<(), String> {
    let told = told_of_a_sleep(said).map(Duration::from_millis);
    match told.is_some_and(|told| told >= SLEPT_AT_LEAST) {
        true => Ok(()),
        false => Err(format!(
            "{when}: a session is told that the machine slept for {told:?}, and not for {SLEPT_AT_LEAST:?} or longer"
        )),
    }
}

fn with_another_program(before: &Drawn, when: &str) -> Result<Drawn, String> {
    let says = || format!("{when}: no other login program came");
    let after = until(COMES_WITHIN, says, || {
        let now = on_the_screens(2)?;
        Ok(now.filter(|now| now.program != before.program))
    })?;
    rests(when)?;
    if [after.core, after.guard] != [before.core, before.guard] {
        return Err(format!("{when}: Bach or its guard was started again"));
    }
    match recorded(Path::new(STATE)).contains(BEGINS_ANEW) {
        true => Ok(after),
        false => Err(format!(
            "{when}: another login program came, but not because of the sleep"
        )),
    }
}

fn begins_nothing(stand: &mut Stand, when: &str) -> Result<(), String> {
    stand.logins(1, when)?;
    stand.keyboard.press(&[ENTER])?;
    stand.logins(1, when)?;
    match Path::new(HOME).join("began").exists() {
        true => Err(format!("{when}: a session began")),
        false => Ok(()),
    }
}

fn is_pressed(unread: &[u8], key: &str) -> bool {
    let words: Vec<u32> = unread
        .chunks_exact(4)
        .filter_map(|word| Some(u32::from_ne_bytes(word.try_into().ok()?)))
        .collect();
    let Ok(key) = key.parse::<u32>() else {
        return false;
    };
    words
        .windows(5)
        .any(|told| matches!(*told, [KEY_EVENT, _, _, which, 1] if which == key))
}

fn holds_unread(program: u32, key: &str) -> Result<bool, String> {
    let cannot = |e: rustix::io::Errno| format!("cannot look at what waits for {program}: {e}");
    let pid = i32::try_from(program).ok().and_then(Pid::from_raw);
    let pid = pid.ok_or("a program without a number")?;
    let process = pidfd_open(pid, PidfdFlags::empty()).map_err(cannot)?;
    let handles = fs::read_dir(format!("/proc/{program}/fd"))
        .map_err(|e| format!("cannot list the handles of {program}: {e}"))?;
    let mut unread = vec![0; UNREAD_MOST];
    for handle in handles.flatten() {
        let is_socket = fs::read_link(handle.path())
            .is_ok_and(|to| to.to_string_lossy().starts_with("socket:"));
        let number = handle.file_name().to_string_lossy().parse::<i32>();
        let (true, Ok(number)) = (is_socket, number) else {
            continue;
        };
        let socket = pidfd_getfd(&process, number, PidfdGetfdFlags::empty()).map_err(cannot)?;
        let peeks = RecvFlags::PEEK | RecvFlags::DONTWAIT;
        let waits = match recv(&socket, unread.as_mut_slice(), peeks) {
            Ok((read, _)) => read,
            Err(rustix::io::Errno::AGAIN) => 0,
            Err(e) => return Err(cannot(e)),
        };
        if is_pressed(unread.get(..waits).unwrap_or_default(), key) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn sleeps(stand: &mut Stand, texts: &mut [Text]) -> Result<(), String> {
    let before = drawn(None, 1, "greetd started from memory")?;
    hears_the_keyboard(before.core)?;
    for text in texts.iter_mut() {
        text.comes_to_its_moment()?;
    }
    let when = "Enter was pressed while the login program stood still";
    stand.types(PERSON.0)?;
    stand.logins(2, when)?;
    presses(&mut stand.keyboard, PASSWORD)?;
    stand.keyboard.has_pressed()?;
    rests(when)?;
    freeze(before.program)?;
    if holds_unread(before.program, ENTER)? {
        return Err(format!("{when}: Enter was there before it was pressed"));
    }
    stand.keyboard.press(&[ENTER])?;
    stand.keyboard.has_pressed()?;
    let says = || format!("{when}: Bach did not pass Enter on");
    until(HEARD_WITHIN, says, || {
        Ok(holds_unread(before.program, ENTER)?.then_some(()))
    })?;
    nap()?;
    let _ = send(before.program, "CONT");
    let when = "the login program sent the password only after the sleep";
    with_another_program(&before, when)?;
    begins_nothing(stand, when)?;
    fs::write(AWAKE, "").map_err(|e| format!("cannot write {AWAKE}: {e}"))?;
    texts.iter_mut().try_for_each(Text::begins_again)?;
    say(
        "vm-guest: the computer slept in the middle of six logins, and each of them began again without a session",
    );
    let when = "the password was typed again after the sleep";
    stand.types(PERSON.0)?;
    stand.logins(2, when)?;
    stand.types(PASSWORD)?;
    stand.begins("wayland", "trial", when)?;
    knows_of_the_sleep(&read(&Path::new(HOME).join("said"))?, when)?;
    kept_nowhere(&[PASSWORD], when)?;
    texts.iter_mut().try_for_each(Text::logs_in)?;
    say("vm-guest: after the sleep all six were let in with the password");
    Ok(())
}

pub fn through_a_sleep(bach: &Path) -> Result<(), String> {
    laid_out()?;
    let seatd = seat(Path::new(SEATD), SEATS)?;
    let mut stand = Stand {
        greetd: started(bach)?,
        keyboard: Keyboard::plugged()?,
        seatd: seatd.id(),
    };
    let mut texts = Vec::new();
    for (moment, (name, _)) in MOMENTS {
        texts.push(Text::starts(bach, moment, name)?);
    }
    let slept = sleeps(&mut stand, &mut texts);
    if slept.is_err() {
        say_what_the_login_did();
        for text in &mut texts {
            let _ = text.hears();
            text.kept.push_str(&text.heard);
            text.kept.push_str(&text.printed().unwrap_or_default());
            for line in last_lines(text.kept.lines()) {
                say(&format!("login of {}| {line}", text.name));
            }
        }
    }
    let mut problems: Vec<String> = slept.err().into_iter().collect();
    for greetd in texts
        .into_iter()
        .map(|text| text.greetd)
        .chain([stand.greetd])
    {
        problems.extend(ends_with_greetd(greetd).err());
    }
    stop(seatd);
    match problems.is_empty() {
        true => Ok(()),
        false => Err(problems.join("; ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(words: [u32; 6]) -> Vec<u8> {
        words.into_iter().flat_map(u32::to_ne_bytes).collect()
    }

    #[test]
    fn only_a_key_that_went_down_counts_as_pressed() {
        let another = event([9, KEY_EVENT, 70, 5_000, 30, 1]);
        let let_go = event([9, KEY_EVENT, 71, 5_050, 28, 0]);
        let pressed = event([9, KEY_EVENT, 72, 5_100, 28, 1]);
        assert!(!is_pressed(&[], ENTER));
        assert!(!is_pressed(
            &[another.clone(), let_go.clone()].concat(),
            ENTER
        ));
        assert!(is_pressed(&[another, pressed, let_go].concat(), ENTER));
    }
}
